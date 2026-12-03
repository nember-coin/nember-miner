// Nember miner: TLS helpers shared by stratum+ssl and the update check.
// Copyright (c) 2026 Nember developers. GPL-3.0, like the rest of the miner.

#pragma once

#include <string>

#include <boost/asio/ssl.hpp>

namespace dev
{
/**
 * @brief Loads the system's root CA certificates into a TLS context.
 * Windows: the "ROOT" certificate store. Elsewhere: the file named by
 * SSL_CERT_FILE, else the first bundle found in the usual Linux places.
 * @return false if no certificates could be loaded (verification will fail).
 */
bool loadRootCertificates(boost::asio::ssl::context& _ctx);

/**
 * @brief Sends the host name in the TLS handshake (SNI), so that servers that
 * host many names (CDNs) present the right certificate. Not set for IP literals.
 */
void setTlsServerName(SSL* _ssl, const std::string& _host);

}  // namespace dev
