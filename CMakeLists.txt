cmake_minimum_required(VERSION 3.5)

include(cmake/cable/bootstrap.cmake)

include(CableBuildInfo)
include(CableBuildType)
include(CableToolchains)
include(HunterGate)

include(defaults/HunterCacheServers)

cable_configure_toolchain(DEFAULT cxx11)

set(HUNTER_CONFIGURATION_TYPES Release CACHE STRING "Build type of Hunter packages")
set(HUNTER_JOBS_NUMBER 6 CACHE STRING "Number of parallel builds used by Hunter")
HunterGate(
    URL "https://github.com/ruslo/hunter/archive/v0.23.214.tar.gz"
    SHA1 "e14bc153a7f16d6a5eeec845fb0283c8fad8c358"
	LOCAL
)

project(kawpowminer)
set(PROJECT_VERSION 1.2.7)
# Name shown on screen, to pools and in the API, and used for the executable.
# The internal CMake project stays "kawpowminer" (kawpowminer_get_buildinfo).
set(NEMBER_DISPLAY_NAME "nember-miner")

cable_set_build_type(DEFAULT Release CONFIGURATION_TYPES Release RelWithDebInfo)

option(ETHASHCL "Build with OpenCL mining" ON)
option(ETHASHCUDA "Build with CUDA mining" ON)
option(ETHASHCPU "Build with CPU mining (only for development)" OFF)
option(ETHDBUS "Build with D-Bus support" OFF)
option(APICORE "Build with API Server support" ON)
option(DEVBUILD "Log developer metrics" OFF)

# propagates CMake configuration options to the compiler
function(configureProject)
	if (ETHASHCL)
		add_definitions(-DETH_ETHASHCL)
	endif()
	if (ETHASHCUDA)
		add_definitions(-DETH_ETHASHCUDA)
	endif()
	if (ETHASHCPU)
		add_definitions(-DETH_ETHASHCPU)
	endif()
	if (ETHDBUS)
		add_definitions(-DETH_DBUS)
	endif()
	if (APICORE)
		add_definitions(-DAPI_CORE)
	endif()
	if (DEVBUILD)
		add_definitions(-DDEV_BUILD)
	endif()
endfunction()

hunter_add_package(Boost COMPONENTS system filesystem thread)
find_package(Boost CONFIG REQUIRED COMPONENTS system filesystem thread)

hunter_add_package(jsoncpp)
find_package(jsoncpp CONFIG REQUIRED)
# Nember: Windows builds use vcpkg instead of Hunter (Hunter 0.23 does not know
# Visual Studio 2022). vcpkg names the static jsoncpp target differently.
if(NOT TARGET jsoncpp_lib_static)
	add_library(jsoncpp_lib_static INTERFACE)
	if(TARGET jsoncpp_static)
		target_link_libraries(jsoncpp_lib_static INTERFACE jsoncpp_static)
	elseif(TARGET JsonCpp::JsonCpp)
		target_link_libraries(jsoncpp_lib_static INTERFACE JsonCpp::JsonCpp)
	else()
		target_link_libraries(jsoncpp_lib_static INTERFACE jsoncpp_lib)
	endif()
endif()

configureProject()

message("----------------------------------------------------------------------------")
message("-- CMake ${CMAKE_VERSION}")
message("-- Build ${CMAKE_BUILD_TYPE} / ${CMAKE_SYSTEM_NAME}")
message("----------------------------------------------------------------- components")
message("-- ETHASHCL         Build OpenCL components                      ${ETHASHCL}")
message("-- ETHASHCUDA       Build CUDA components                        ${ETHASHCUDA}")
message("-- ETHASHCPU        Build CPU components (only for development)  ${ETHASHCPU}")
message("-- ETHDBUS          Build D-Bus components                       ${ETHDBUS}")
message("-- APICORE          Build API Server components                  ${APICORE}")
message("-- DEVBUILD         Build with dev logging                       ${DEVBUILD}")
message("----------------------------------------------------------------------------")
message("")

include(EthCompilerSettings)
# Nember: link the MSVC runtime statically (/MT) to match the vcpkg
# x64-windows-static libraries, so the .exe needs no Visual C++ redistributable.
option(NEMBER_STATIC_MSVC_RUNTIME "Link the MSVC runtime statically" OFF)
if(MSVC AND NEMBER_STATIC_MSVC_RUNTIME)
	foreach(flags CMAKE_C_FLAGS_RELEASE CMAKE_CXX_FLAGS_RELEASE CMAKE_C_FLAGS_RELWITHDEBINFO CMAKE_CXX_FLAGS_RELWITHDEBINFO)
		string(REPLACE "/MD" "/MT" ${flags} "${${flags}}")
	endforeach()
	# Windows system libraries that a static OpenSSL needs.
	link_libraries(crypt32 ws2_32 user32 advapi32)
endif()
if(UNIX AND NOT APPLE)
    set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -static-libstdc++")
endif()


cable_add_buildinfo_library(PROJECT_NAME ${PROJECT_NAME})
# Nember: display name and plain version next to the generated buildinfo.h
# (cmake/cable is an upstream submodule, so its struct is not changed).
# Included as <kawpowminer/nember_version.h> by every target that links
# kawpowminer-buildinfo.
configure_file(cmake/nember_version.h.in ${CMAKE_BINARY_DIR}/kawpowminer/nember_version.h @ONLY)

# Nember: EmberPow ethash library, vendored and changed in ethash/ (not from Hunter).
# Added after the compiler settings so it gets the same flags (for example /MT).
add_subdirectory(ethash)
add_subdirectory(libprogpow)
add_subdirectory(libdevcore)
add_subdirectory(libethcore)
add_subdirectory(libhwmon)
add_subdirectory(libpoolprotocols)

if (ETHASHCL)
	add_subdirectory(libethash-cl)
endif ()
if (ETHASHCUDA)
	add_subdirectory(libethash-cuda)
endif ()
if (ETHASHCPU)
	add_subdirectory(libethash-cpu)
endif ()
if (APICORE)
	add_subdirectory(libapicore)
endif()

add_subdirectory(kawpowminer)


if(WIN32)
	set(CPACK_GENERATOR ZIP)
else()
	set(CPACK_GENERATOR TGZ)
endif()
set(CPACK_PACKAGE_FILE_NAME ${PROJECT_NAME})
set(CPACK_PACKAGE_CHECKSUM SHA256)
set(CPACK_INCLUDE_TOPLEVEL_DIRECTORY FALSE)
include(CPack)
