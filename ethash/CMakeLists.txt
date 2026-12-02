cmake_minimum_required(VERSION 3.5)
project(nember_ethash C CXX)

# Nember: the ethash/KawPow library is vendored from cpp-kawpow 1.1.0
# (https://github.com/RavenCommunity/cpp-kawpow, Apache License 2.0) and
# changed for EmberPow. The node (nember-coin/nember, src/crypto/ethash) has
# the same changes; both must give the results in test/progpow_test_vectors.hpp.

add_library(keccak STATIC
    lib/keccak/keccak.c
    lib/keccak/keccakf800.c
    lib/keccak/keccakf1600.c
)
target_include_directories(keccak PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/include)

add_library(ethash STATIC
    lib/ethash/ethash.cpp
    lib/ethash/managed.cpp
    lib/ethash/primes.c
    lib/ethash/progpow.cpp
)
target_include_directories(ethash
    PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/include
    PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/lib
)
target_link_libraries(ethash PUBLIC keccak)
set_target_properties(keccak ethash PROPERTIES POSITION_INDEPENDENT_CODE ON)
if(CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang")
    target_compile_options(ethash PRIVATE $<$<COMPILE_LANGUAGE:CXX>:-fno-rtti>)
endif()
add_library(ethash::ethash ALIAS ethash)

option(NEMBER_ETHASH_TESTS "Build the EmberPow test vector check (emberpow-test)" ON)
if(NEMBER_ETHASH_TESTS)
    add_executable(emberpow-test test/emberpow_test.cpp)
    target_link_libraries(emberpow-test PRIVATE ethash)
    enable_testing()
    add_test(NAME emberpow-test COMMAND emberpow-test)
endif()
