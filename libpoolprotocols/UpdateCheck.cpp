// Nember miner: background check for a newer release.
// Copyright (c) 2026 Nember developers. GPL-3.0, like the rest of the miner.

#include "UpdateCheck.h"
#include "TlsUtil.h"

#include <algorithm>
#include <cctype>
#include <condition_variable>
#include <cstdlib>
#include <memory>
#include <mutex>
#include <sstream>
#include <thread>
#include <vector>

#include <boost/asio.hpp>
#include <boost/asio/ssl.hpp>

#include <json/json.h>

#include <kawpowminer/nember_version.h>
#include <libdevcore/Log.h>

using boost::asio::ip::tcp;

namespace dev
{
namespace eth
{
namespace
{
const std::string c_defaultUrl = NEMBER_UPDATE_URL_TEXT;
const std::string c_releasesUrl = "https://github.com/nember-coin/nember-miner/releases";
const int c_timeoutSeconds = 5;
const std::size_t c_maxResponse = 64 * 1024;
const auto c_firstDelay = std::chrono::seconds(10);  // let the startup messages pass first
const auto c_interval = std::chrono::hours(24);

std::mutex s_mutex;
std::condition_variable s_cv;
bool s_stop = false;
std::thread s_thread;
boost::asio::io_service* s_io = nullptr;  // request in flight, guarded by s_mutex

// With -v 1 the outcome of each check is logged; otherwise failures are silent.
void verbose(const std::string& _msg)
{
    if (g_logOptions & LOG_JSON)
        cnote << "Update check: " << _msg;
}

struct Url
{
    bool tls = true;
    std::string host;
    std::string port;
    std::string path;
};

bool parseUrl(const std::string& _s, Url& _url)
{
    std::string rest;
    if (_s.compare(0, 8, "https://") == 0)
    {
        _url.tls = true;
        _url.port = "443";
        rest = _s.substr(8);
    }
    else if (_s.compare(0, 7, "http://") == 0)
    {
        _url.tls = false;
        _url.port = "80";
        rest = _s.substr(7);
    }
    else
        return false;

    auto slash = rest.find('/');
    std::string hostport = rest.substr(0, slash);
    _url.path = (slash == std::string::npos) ? "/" : rest.substr(slash);
    auto colon = hostport.rfind(':');
    if (colon != std::string::npos && hostport.find(']') == std::string::npos)
    {
        _url.port = hostport.substr(colon + 1);
        hostport = hostport.substr(0, colon);
    }
    _url.host = hostport;
    if (_url.host.empty() || _url.port.empty())
        return false;
    for (char c : _url.host + _url.path)
        if (c <= ' ' || c == 0x7f)
            return false;  // no spaces or control characters in the request line
    return true;
}

std::vector<unsigned long> versionParts(const std::string& _v)
{
    std::vector<unsigned long> parts;
    std::string s = _v.substr(0, _v.find_first_of("-+"));
    std::istringstream in(s);
    std::string item;
    while (std::getline(in, item, '.'))
    {
        if (item.empty() || item.size() > 9 ||
            !std::all_of(item.begin(), item.end(), [](char c) { return std::isdigit((unsigned char)c); }))
            return {};
        parts.push_back(std::stoul(item));
    }
    return parts;
}

// Removes HTTP/1.1 chunked transfer encoding.
bool dechunk(const std::string& _in, std::string& _out)
{
    _out.clear();
    std::size_t pos = 0;
    while (pos < _in.size())
    {
        auto eol = _in.find("\r\n", pos);
        if (eol == std::string::npos)
            return false;
        unsigned long size = 0;
        try
        {
            size = std::stoul(_in.substr(pos, eol - pos), nullptr, 16);
        }
        catch (...)
        {
            return false;
        }
        if (size == 0)
            return true;
        pos = eol + 2;
        // Compare without adding: a huge chunk size must not wrap pos around.
        if (pos > _in.size() || size > _in.size() - pos || size > c_maxResponse - _out.size())
            return false;
        _out.append(_in, pos, size);
        pos += size + 2;
    }
    return false;
}

// Plain HTTP GET of _url (HTTPS with certificate and host name verification).
// Gives up after c_timeoutSeconds. Returns false with _error set on any failure.
bool httpGet(const Url& _url, std::string& _body, std::string& _error)
{
    boost::asio::io_service io;
    boost::asio::ssl::context ctx(boost::asio::ssl::context::tls_client);
    ctx.set_options(boost::asio::ssl::context::default_workarounds |
                    boost::asio::ssl::context::no_sslv2 | boost::asio::ssl::context::no_sslv3 |
                    boost::asio::ssl::context::no_tlsv1 | boost::asio::ssl::context::no_tlsv1_1);
    if (_url.tls && !loadRootCertificates(ctx))
        verbose("no root CA certificates found");

    boost::asio::ssl::stream<tcp::socket> stream(io, ctx);
    tcp::socket& socket = stream.next_layer();
    tcp::resolver resolver(io);
    boost::asio::deadline_timer timer(io);
    boost::asio::streambuf response(c_maxResponse);
    std::string request;
    boost::system::error_code result = boost::asio::error::would_block;
    bool timedOut = false;

    if (_url.tls)
    {
        stream.set_verify_mode(boost::asio::ssl::verify_peer);
        stream.set_verify_callback(boost::asio::ssl::rfc2818_verification(_url.host));
        setTlsServerName(stream.native_handle(), _url.host);
    }

    std::ostringstream req;
    req << "GET " << _url.path << " HTTP/1.0\r\n"
        << "Host: " << _url.host << "\r\n"
        << "User-Agent: " NEMBER_DISPLAY_NAME "/" NEMBER_VERSION "\r\n"
        << "Accept: application/json\r\n"
        << "Connection: close\r\n\r\n";
    request = req.str();

    auto finish = [&](const boost::system::error_code& _ec) {
        result = _ec;
        timer.cancel();
    };
    auto onRead = [&](const boost::system::error_code& _ec, std::size_t) {
        // The server closes the connection after the body (HTTP/1.0).
        if (_ec == boost::asio::error::eof || _ec == boost::asio::ssl::error::stream_truncated)
            finish(boost::system::error_code());
        else if (!_ec)
            finish(boost::asio::error::message_size);  // body larger than the limit
        else
            finish(_ec);
    };
    auto onWrite = [&](const boost::system::error_code& _ec, std::size_t) {
        if (_ec)
            return finish(_ec);
        if (_url.tls)
            boost::asio::async_read(stream, response, onRead);
        else
            boost::asio::async_read(socket, response, onRead);
    };
    auto onHandshake = [&](const boost::system::error_code& _ec) {
        if (_ec)
            return finish(_ec);
        boost::asio::async_write(stream, boost::asio::buffer(request), onWrite);
    };
    auto onConnect = [&](const boost::system::error_code& _ec, const tcp::endpoint&) {
        if (_ec)
            return finish(_ec);
        if (_url.tls)
            stream.async_handshake(boost::asio::ssl::stream_base::client, onHandshake);
        else
            boost::asio::async_write(socket, boost::asio::buffer(request), onWrite);
    };
    resolver.async_resolve(_url.host, _url.port,
        [&](const boost::system::error_code& _ec, tcp::resolver::results_type _results) {
            if (_ec)
                return finish(_ec);
            boost::asio::async_connect(socket, _results, onConnect);
        });

    timer.expires_from_now(boost::posix_time::seconds(c_timeoutSeconds));
    timer.async_wait([&](const boost::system::error_code& _ec) {
        if (_ec)
            return;  // cancelled: the request finished in time
        timedOut = true;
        boost::system::error_code ignored;
        resolver.cancel();
        socket.close(ignored);
    });

    {
        std::lock_guard<std::mutex> l(s_mutex);
        if (s_stop)
            return false;
        s_io = &io;
    }
    try
    {
        io.run();
    }
    catch (const std::exception& _ex)
    {
        result = boost::asio::error::fault;
        _error = _ex.what();
    }
    {
        std::lock_guard<std::mutex> l(s_mutex);
        s_io = nullptr;
    }

    if (timedOut)
    {
        _error = "timed out after " + std::to_string(c_timeoutSeconds) + " s";
        return false;
    }
    if (result)
    {
        if (_error.empty())
            _error = result.message();
        return false;
    }

    std::string raw(boost::asio::buffers_begin(response.data()),
        boost::asio::buffers_end(response.data()));
    auto split = raw.find("\r\n\r\n");
    if (split == std::string::npos)
    {
        _error = "malformed HTTP response";
        return false;
    }
    std::string headers = raw.substr(0, split);
    std::string status = headers.substr(0, headers.find("\r\n"));
    if (status.compare(0, 5, "HTTP/") != 0 || status.find(" 200") == std::string::npos)
    {
        _error = "server answered '" + status.substr(0, 64) + "'";
        return false;
    }
    std::string lower = headers;
    std::transform(lower.begin(), lower.end(), lower.begin(),
        [](unsigned char c) { return (char)std::tolower(c); });
    if (lower.find("transfer-encoding: chunked") != std::string::npos)
    {
        if (!dechunk(raw.substr(split + 4), _body))
        {
            _error = "malformed chunked body";
            return false;
        }
    }
    else
        _body = raw.substr(split + 4);
    return true;
}

void checkOnce()
{
    const char* env = getenv("NEMBER_UPDATE_URL");
    std::string urlText = env && *env ? env : c_defaultUrl;
    Url url;
    if (!parseUrl(urlText, url))
    {
        verbose("invalid URL " + urlText.substr(0, 200));
        return;
    }

    std::string body, error;
    if (!httpGet(url, body, error))
    {
        verbose(error);
        return;
    }

    Json::Value root;
    Json::CharReaderBuilder builder;
    std::string errs;
    std::istringstream in(body);
    if (!Json::parseFromStream(builder, in, &root, &errs) || !root.isObject() ||
        !root["latest"].isString())
    {
        verbose("the version file is not valid JSON with a \"latest\" string");
        return;
    }

    // Only digits and dots are shown: nothing from the file reaches the terminal
    // unchecked (no escape sequences).
    std::string latest = root["latest"].asString();
    if (versionParts(latest).empty() || latest.size() > 32 ||
        latest.find_first_not_of("0123456789.") != std::string::npos)
    {
        verbose("\"latest\" is not a version number");
        return;
    }

    if (!UpdateCheck::isNewer(latest, NEMBER_VERSION))
    {
        verbose("up to date (latest " + latest + ")");
        return;
    }

    // Link only to the project's own pages, whatever the file says.
    std::string link = c_releasesUrl;
    if (root["url"].isString())
    {
        std::string u = root["url"].asString();
        bool known = u.compare(0, 31, "https://github.com/nember-coin/") == 0 ||
                     u.compare(0, 19, "https://nember.org/") == 0;
        bool printable = u.size() <= 200 &&
                         std::all_of(u.begin(), u.end(), [](char c) { return c > ' ' && c < 0x7f; });
        if (known && printable)
            link = u;
    }

    cwarn << EthYellow "A newer " NEMBER_DISPLAY_NAME " is available: " << latest
          << " (this is " NEMBER_VERSION "). Mining continues." EthReset;
    cwarn << EthYellow "Download it from " << link << EthReset;
}

void threadMain()
{
    setThreadName("update");
    auto wait = std::chrono::steady_clock::duration(c_firstDelay);
    while (true)
    {
        {
            std::unique_lock<std::mutex> l(s_mutex);
            if (s_cv.wait_for(l, wait, [] { return s_stop; }))
                return;
        }
        try
        {
            checkOnce();
        }
        catch (const std::exception& _ex)
        {
            verbose(_ex.what());
        }
        catch (...)
        {
        }
        wait = c_interval;
    }
}

}  // namespace

bool UpdateCheck::isNewer(const std::string& _a, const std::string& _b)
{
    auto a = versionParts(_a);
    auto b = versionParts(_b);
    if (a.empty() || b.empty())
        return false;
    std::size_t n = std::max(a.size(), b.size());
    a.resize(n, 0);
    b.resize(n, 0);
    return a > b;
}

void UpdateCheck::start()
{
    std::lock_guard<std::mutex> l(s_mutex);
    if (s_thread.joinable())
        return;
    s_stop = false;
    try
    {
        s_thread = std::thread(threadMain);
    }
    catch (...)
    {
        // No thread, no check: mining is unaffected.
    }
}

void UpdateCheck::stop()
{
    {
        std::lock_guard<std::mutex> l(s_mutex);
        s_stop = true;
        if (s_io)
            s_io->stop();
    }
    s_cv.notify_all();
    if (s_thread.joinable())
        s_thread.join();
}

}  // namespace eth
}  // namespace dev
