hunter_config(CURL VERSION ${HUNTER_CURL_VERSION} CMAKE_ARGS HTTP_ONLY=ON CMAKE_USE_OPENSSL=ON CMAKE_USE_LIBSSH2=OFF CURL_CA_PATH=none)
hunter_config(Boost VERSION 1.70.0-p0)

# Hunter v0.23.214 defaults to OpenSSL 1.1.1c (end-of-life) and jsoncpp 1.8.0.
# OpenSSL is linked statically for stratum+ssl, and jsoncpp parses pool JSON,
# so both are pinned to supported releases here. OpenSSL 3.5 is the LTS series
# (supported until 2030-04-08); the Windows build uses the same versions from vcpkg.
# The SHA1 is of the tarball whose SHA256 openssl-library.org publishes
# (809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03).
hunter_config(OpenSSL
    VERSION 3.5.10
    URL "https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz"
    SHA1 ac76a8328b88684130bd89ade4ae30e2627fe0ab
)
hunter_config(jsoncpp
    VERSION 1.9.6
    URL "https://github.com/open-source-parsers/jsoncpp/archive/1.9.6.tar.gz"
    SHA1 fb695d42da4a60e1d25d0757eff8308827f07240
    CMAKE_ARGS
        JSONCPP_WITH_TESTS=OFF
        JSONCPP_WITH_POST_BUILD_UNITTEST=OFF
        JSONCPP_WITH_PKGCONFIG_SUPPORT=OFF
        JSONCPP_WITH_CMAKE_PACKAGE=ON
        BUILD_SHARED_LIBS=OFF
        BUILD_STATIC_LIBS=ON
        BUILD_OBJECT_LIBS=OFF
)
