// Nember miner: TLS helpers shared by stratum+ssl and the update check.
// Copyright (c) 2026 Nember developers. GPL-3.0, like the rest of the miner.
// Root certificate loading moved here from EthStratumClient.cpp (kawpowminer).

#include "TlsUtil.h"

#include <cstdlib>

#include <boost/asio/ip/address.hpp>

#ifdef _WIN32
// Needed for certificates validation on TLS connections
#include <windows.h>
#include <wincrypt.h>
#endif

namespace dev
{
bool loadRootCertificates(boost::asio::ssl::context& _ctx)
{
#ifdef _WIN32
    HCERTSTORE hStore = CertOpenSystemStore(0, "ROOT");
    if (hStore == nullptr)
        return false;

    X509_STORE* store = X509_STORE_new();
    if (store == nullptr)
    {
        CertCloseStore(hStore, 0);
        return false;
    }
    unsigned count = 0;
    PCCERT_CONTEXT pContext = nullptr;
    while ((pContext = CertEnumCertificatesInStore(hStore, pContext)) != nullptr)
    {
        const unsigned char* der = pContext->pbCertEncoded;
        X509* x509 = d2i_X509(nullptr, &der, pContext->cbCertEncoded);
        if (x509 != nullptr)
        {
            if (X509_STORE_add_cert(store, x509) == 1)
                count++;
            X509_free(x509);
        }
    }
    CertCloseStore(hStore, 0);

    SSL_CTX_set_cert_store(_ctx.native_handle(), store);  // takes ownership of store
    return count > 0;
#else
    const char* certPath = getenv("SSL_CERT_FILE");
    if (certPath)
    {
        boost::system::error_code ec;
        _ctx.load_verify_file(certPath, ec);
        return !ec;
    }
    // Debian/Ubuntu, Fedora/RHEL, openSUSE, Alpine/Arch
    static const char* const bundles[] = {"/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt", "/etc/ssl/ca-bundle.pem", "/etc/ssl/cert.pem"};
    for (const char* bundle : bundles)
    {
        boost::system::error_code ec;
        _ctx.load_verify_file(bundle, ec);
        if (!ec)
            return true;
    }
    return false;
#endif
}

void setTlsServerName(SSL* _ssl, const std::string& _host)
{
    boost::system::error_code ec;
    boost::asio::ip::make_address(_host, ec);
    if (ec && !_host.empty())  // not an IP address
        SSL_set_tlsext_host_name(_ssl, _host.c_str());
}

}  // namespace dev
