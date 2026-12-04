set(SOURCES
	PoolURI.cpp PoolURI.h
	PoolClient.h
	PoolManager.h PoolManager.cpp
	testing/SimulateClient.h testing/SimulateClient.cpp
	stratum/EthStratumClient.h stratum/EthStratumClient.cpp
	stratum/utilstrencodings.h stratum/utilstrencodings.cpp
	stratum/uint256.h stratum/uint256.cpp
	stratum/arith_uint256.h stratum/arith_uint256.cpp
	getwork/EthGetworkClient.h getwork/EthGetworkClient.cpp
	TlsUtil.h TlsUtil.cpp
	UpdateCheck.h UpdateCheck.cpp
)

if(HUNTER_ENABLED)
	# OpenSSL 3.x is pinned in cmake/Hunter/config.cmake. The FindOpenSSL
	# module of Hunter v0.23.214 predates OpenSSL 3: it cannot read the 3.x
	# version header, and OpenSSL 3 installs its libraries into lib64 on
	# x86_64 Linux. So the static libraries are taken from Hunter's install
	# directory here.
	hunter_add_package(OpenSSL)
	find_path(NEMBER_OPENSSL_INCLUDE_DIR openssl/ssl.h
		PATHS "${OPENSSL_ROOT}/include" NO_DEFAULT_PATH)
	find_library(NEMBER_OPENSSL_SSL_LIBRARY NAMES libssl.a
		PATHS "${OPENSSL_ROOT}/lib64" "${OPENSSL_ROOT}/lib" NO_DEFAULT_PATH)
	find_library(NEMBER_OPENSSL_CRYPTO_LIBRARY NAMES libcrypto.a
		PATHS "${OPENSSL_ROOT}/lib64" "${OPENSSL_ROOT}/lib" NO_DEFAULT_PATH)
	if(NOT NEMBER_OPENSSL_INCLUDE_DIR OR NOT NEMBER_OPENSSL_SSL_LIBRARY OR NOT NEMBER_OPENSSL_CRYPTO_LIBRARY)
		message(FATAL_ERROR "OpenSSL from Hunter not found under ${OPENSSL_ROOT}")
	endif()
	file(STRINGS "${NEMBER_OPENSSL_INCLUDE_DIR}/openssl/opensslv.h" _nember_openssl_version
		REGEX "^#[\t ]*define[\t ]+OPENSSL_VERSION_STR[\t ]+\"")
	if(NOT _nember_openssl_version)
		message(FATAL_ERROR "OpenSSL 3 or newer is required (${NEMBER_OPENSSL_INCLUDE_DIR})")
	endif()
	string(REGEX REPLACE ".*\"(.*)\".*" "\\1" _nember_openssl_version "${_nember_openssl_version}")
	message(STATUS "OpenSSL ${_nember_openssl_version}: ${NEMBER_OPENSSL_SSL_LIBRARY}")

	find_package(Threads REQUIRED)
	add_library(OpenSSL::Crypto STATIC IMPORTED)
	set_target_properties(OpenSSL::Crypto PROPERTIES
		IMPORTED_LOCATION "${NEMBER_OPENSSL_CRYPTO_LIBRARY}"
		IMPORTED_LINK_INTERFACE_LANGUAGES "C"
		INTERFACE_INCLUDE_DIRECTORIES "${NEMBER_OPENSSL_INCLUDE_DIR}"
		INTERFACE_LINK_LIBRARIES "${CMAKE_DL_LIBS};Threads::Threads")
	add_library(OpenSSL::SSL STATIC IMPORTED)
	set_target_properties(OpenSSL::SSL PROPERTIES
		IMPORTED_LOCATION "${NEMBER_OPENSSL_SSL_LIBRARY}"
		IMPORTED_LINK_INTERFACE_LANGUAGES "C"
		INTERFACE_INCLUDE_DIRECTORIES "${NEMBER_OPENSSL_INCLUDE_DIR}"
		INTERFACE_LINK_LIBRARIES OpenSSL::Crypto)
else()
	find_package(OpenSSL REQUIRED)
endif()

add_library(poolprotocols ${SOURCES})
target_link_libraries(poolprotocols PRIVATE devcore kawpowminer-buildinfo ethash::ethash Boost::system jsoncpp_lib_static OpenSSL::SSL OpenSSL::Crypto)
target_include_directories(poolprotocols PRIVATE ..)
