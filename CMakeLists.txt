######## TextDetect — uchardet-compatible native library ########
#
# Builds the Rust C ABI (cdylib + staticlib) via cargo and installs a
# consumable package:
#
#   <prefix>/include/uchardet.h                  (#include <uchardet.h>)
#   <prefix>/include/uchardet/uchardet.h         (#include <uchardet/uchardet.h>, upstream layout)
#   <prefix>/lib/libuchardet.so.0.0.1 (+ .so.0, .so symlinks)   Linux
#   <prefix>/bin/uchardet.dll + <prefix>/lib/uchardet.lib       Windows
#   <prefix>/lib/libuchardet.a / uchardet_static.lib            static
#   <prefix>/lib/cmake/TextDetect/TextDetectConfig.cmake              (TextDetect::TextDetect)
#   <prefix>/lib/pkgconfig/uchardet.pc
#
# Consumers only need find_package(TextDetect) — no Rust toolchain, no
# knowledge of the workspace layout.
#
# Options:
#   RUSTCED_BUILD_TESTS    build the C/C++ ABI test consumers (default ON)
#   RUSTCED_BUILD_EXAMPLES build the example consumers (default OFF)
#   RUSTCED_SHARED         link tests against the shared library (default ON)
#
cmake_minimum_required(VERSION 3.16)

project(TextDetect
    VERSION 0.1.0
    DESCRIPTION "TextDetect — uchardet-compatible character encoding detection"
    LANGUAGES C CXX)

include(GNUInstallDirs)
include(CMakePackageConfigHelpers)

set(RUSTCED_SOVERSION 0)   # matches upstream uchardet's SOVERSION
set(RUSTCED_DRV_VERSION 0.0.1)  # real file version (project version)

######## Find cargo and build the native library ########

find_program(CARGO_EXECUTABLE NAMES cargo DOC "The cargo executable")
if(NOT CARGO_EXECUTABLE)
    message(FATAL_ERROR
        "cargo was not found. Building TextDetect's native library requires a \
Rust toolchain; install one from https://rustup.rs or set CARGO_EXECUTABLE.")
endif()

set(RUSTCED_CARGO_TARGET_DIR "${CMAKE_CURRENT_SOURCE_DIR}/target"
    CACHE PATH "Cargo target directory (must match CARGO_TARGET_DIR if you set that env var)")

# One cargo invocation builds the cdylib and the staticlib.
add_custom_target(rustced_native
    COMMAND ${CARGO_EXECUTABLE} build --release -p ced-cabi
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}
    COMMENT "Building TextDetect native library (cargo, release)"
    VERBATIM
    BYPRODUCTS
        "${RUSTCED_CARGO_TARGET_DIR}/release/libuchardet.so"
        "${RUSTCED_CARGO_TARGET_DIR}/release/libuchardet.a"
        "${RUSTCED_CARGO_TARGET_DIR}/release/libuchardet.dylib"
        "${RUSTCED_CARGO_TARGET_DIR}/release/uchardet.dll"
        "${RUSTCED_CARGO_TARGET_DIR}/release/uchardet.dll.lib"
        "${RUSTCED_CARGO_TARGET_DIR}/release/libuchardet.dll.a"
        "${RUSTCED_CARGO_TARGET_DIR}/release/uchardet.lib"
    VERBATIM)

# The cdylib's soname is libuchardet.so.0 (upstream-compatible); the
# loader therefore looks for that name. Expose it in the cargo target
# directory so in-tree test executables run without installation.
if(NOT WIN32)
    add_custom_command(TARGET rustced_native POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E create_symlink
            "libuchardet.so"
            "${RUSTCED_CARGO_TARGET_DIR}/release/libuchardet.so.0"
        COMMENT "Exposing libuchardet.so.0 soname in the cargo target dir")
endif()

# Locate the artifacts produced by cargo for this platform.
function(rustced_find_artifacts)
    set(dir "${RUSTCED_CARGO_TARGET_DIR}/release")
    set(RUSTCED_SHARED_LIB "" PARENT_SCOPE)
    set(RUSTCED_IMPORT_LIB "" PARENT_SCOPE)
    set(RUSTCED_STATIC_LIB "" PARENT_SCOPE)
    set(RUSTCED_DLL "" PARENT_SCOPE)

    if(WIN32)
        if(EXISTS "${dir}/uchardet.dll")
            set(RUSTCED_DLL "${dir}/uchardet.dll")
        endif()
        foreach(imp uchardet.dll.lib libuchardet.dll.a uchardet.lib)
            if(EXISTS "${dir}/${imp}")
                set(RUSTCED_IMPORT_LIB "${dir}/${imp}")
                break()
            endif()
        endforeach()
        # staticlib: uchardet.lib (MSVC) or libuchardet.a (GNU)
        if(EXISTS "${dir}/uchardet.lib" AND NOT RUSTCED_IMPORT_LIB STREQUAL "${dir}/uchardet.lib")
            set(RUSTCED_STATIC_LIB "${dir}/uchardet.lib")
        elseif(EXISTS "${dir}/libuchardet.a")
            set(RUSTCED_STATIC_LIB "${dir}/libuchardet.a")
        endif()
    else()
        if(EXISTS "${dir}/libuchardet.so")
            set(RUSTCED_SHARED_LIB "${dir}/libuchardet.so")
        elseif(EXISTS "${dir}/libuchardet.dylib")
            set(RUSTCED_SHARED_LIB "${dir}/libuchardet.dylib")
        endif()
        if(EXISTS "${dir}/libuchardet.a")
            set(RUSTCED_STATIC_LIB "${dir}/libuchardet.a")
        endif()
    endif()

    set(RUSTCED_SHARED_LIB ${RUSTCED_SHARED_LIB} PARENT_SCOPE)
    set(RUSTCED_IMPORT_LIB ${RUSTCED_IMPORT_LIB} PARENT_SCOPE)
    set(RUSTCED_STATIC_LIB ${RUSTCED_STATIC_LIB} PARENT_SCOPE)
    set(RUSTCED_DLL ${RUSTCED_DLL} PARENT_SCOPE)
endfunction()

rustced_find_artifacts()

if(NOT RUSTCED_SHARED_LIB AND NOT RUSTCED_DLL AND NOT RUSTCED_STATIC_LIB)
    # Artifacts not built yet (fresh checkout): they appear after the
    # rustced_native target builds. The install rules and test targets
    # below use generator expressions / build-order dependencies, so a
    # plain `cmake --build` followed by re-running this script works.
    message(STATUS
        "TextDetect native artifacts not present yet; they will be built by \
the 'rustced_native' target. Re-run cmake after building if tests fail \
to configure.")
endif()

######## Interface library for in-tree consumers ########

# Header-only interface target; the library to link is chosen per
# consumer below.
add_library(rustced_headers INTERFACE)
target_include_directories(rustced_headers INTERFACE
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
    $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>)

######## Install rules ########

# Headers: both the upstream-style <uchardet/uchardet.h> include path
# (what an existing uchardet consumer uses) and the top-level
# <uchardet.h> convenience path.
install(FILES include/uchardet.h
    DESTINATION ${CMAKE_INSTALL_INCLUDEDIR})
install(FILES include/uchardet.h
    DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}/uchardet)

# Libraries. On Linux/macOS the versioned shared-library layout is
# created here (real file + soname symlink + dev symlink); on Windows
# the DLL goes to bin/ and the import library to lib/.
if(RUSTCED_SHARED_LIB OR RUSTCED_DLL)
    if(WIN32)
        install(FILES ${RUSTCED_DLL} DESTINATION ${CMAKE_INSTALL_BINDIR})
        install(FILES ${RUSTCED_IMPORT_LIB}
            DESTINATION ${CMAKE_INSTALL_LIBDIR}
            RENAME uchardet.lib)   # upstream-compatible import library name
    else()
        set(_real "${CMAKE_CURRENT_BINARY_DIR}/install-lib/libuchardet.so.${RUSTCED_DRV_VERSION}")
        add_custom_command(TARGET rustced_native POST_BUILD
            COMMAND ${CMAKE_COMMAND} -E make_directory
                "${CMAKE_CURRENT_BINARY_DIR}/install-lib"
            COMMAND ${CMAKE_COMMAND} -E copy_if_different
                "${RUSTCED_CARGO_TARGET_DIR}/release/libuchardet.so" "${_real}"
            COMMAND ${CMAKE_COMMAND} -E create_symlink
                "libuchardet.so.${RUSTCED_DRV_VERSION}"
                "${CMAKE_CURRENT_BINARY_DIR}/install-lib/libuchardet.so.${RUSTCED_SOVERSION}"
            COMMAND ${CMAKE_COMMAND} -E create_symlink
                "libuchardet.so.${RUSTCED_SOVERSION}"
                "${CMAKE_CURRENT_BINARY_DIR}/install-lib/libuchardet.so"
            COMMENT "Preparing versioned libuchardet.so install layout")
        install(DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/install-lib/"
            DESTINATION ${CMAKE_INSTALL_LIBDIR}
            FILES_MATCHING PATTERN "libuchardet.so*")
    endif()
endif()

if(RUSTCED_STATIC_LIB)
    if(WIN32)
        # Renamed to avoid colliding with the shared import library.
        install(FILES ${RUSTCED_STATIC_LIB}
            DESTINATION ${CMAKE_INSTALL_LIBDIR} RENAME uchardet_static.lib)
    else()
        install(FILES ${RUSTCED_STATIC_LIB} DESTINATION ${CMAKE_INSTALL_LIBDIR})
    endif()
endif()

# pkg-config file, upstream compatible. Generated at INSTALL time so
# that `cmake --install --prefix ...` produces correct absolute paths
# (the configure-time prefix may differ from the install-time one).
install(CODE "
    set(RUSTCED_PC_VERSION \"${PROJECT_VERSION}\")
    set(RUSTCED_PC_LIBDIR \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}\")
    set(RUSTCED_PC_INCLUDEDIR \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_INCLUDEDIR}\")
    file(MAKE_DIRECTORY
        \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}/pkgconfig\")
    configure_file(\"${CMAKE_CURRENT_SOURCE_DIR}/cmake/uchardet.pc.in\"
        \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}/pkgconfig/uchardet.pc\"
        @ONLY)
")

# CMake package config.
configure_package_config_file(
    cmake/TextDetectConfig.cmake.in
    "${CMAKE_CURRENT_BINARY_DIR}/TextDetectConfig.cmake"
    INSTALL_DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/TextDetect)
write_basic_package_version_file(
    "${CMAKE_CURRENT_BINARY_DIR}/TextDetectConfigVersion.cmake"
    VERSION ${PROJECT_VERSION}
    COMPATIBILITY AnyNewerVersion)
install(FILES
    "${CMAKE_CURRENT_BINARY_DIR}/TextDetectConfig.cmake"
    "${CMAKE_CURRENT_BINARY_DIR}/TextDetectConfigVersion.cmake"
    DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/TextDetect)

######## In-tree C/C++ test consumers ########

option(RUSTCED_BUILD_TESTS "Build the C/C++ ABI test consumers" ON)
option(RUSTCED_BUILD_EXAMPLES "Build the example consumers" OFF)
option(RUSTCED_SHARED "Link tests against the shared library" ON)

function(rustced_add_consumer target)
    add_executable(${target} ${ARGN})
    add_dependencies(${target} rustced_native)
    target_link_libraries(${target} PRIVATE rustced_headers)
    if(RUSTCED_SHARED AND (RUSTCED_SHARED_LIB OR RUSTCED_DLL))
        if(WIN32)
            target_link_libraries(${target} PRIVATE ${RUSTCED_IMPORT_LIB})
            # Run-time DLL lookup: put the DLL next to the executable.
            add_custom_command(TARGET ${target} POST_BUILD
                COMMAND ${CMAKE_COMMAND} -E copy_if_different
                    "${RUSTCED_DLL}" "$<TARGET_FILE_DIR:${target}>")
        else()
            target_link_libraries(${target} PRIVATE ${RUSTCED_SHARED_LIB})
            set_target_properties(${target} PROPERTIES
                BUILD_RPATH "${RUSTCED_CARGO_TARGET_DIR}/release")
        endif()
    elseif(RUSTCED_STATIC_LIB)
        target_link_libraries(${target} PRIVATE ${RUSTCED_STATIC_LIB})
    else()
        message(FATAL_ERROR "No TextDetect native library found; build rustced_native first.")
    endif()
endfunction()

if(RUSTCED_BUILD_TESTS AND EXISTS ${CMAKE_CURRENT_SOURCE_DIR}/c-tests)
    rustced_add_consumer(test_abi
        c-tests/test_abi.c c-tests/samples.c c-tests/samples_table.c)
    target_include_directories(test_abi PRIVATE c-tests)
    add_test(NAME abi_c COMMAND test_abi)

    rustced_add_consumer(test_abi_cpp
        c-tests/test_abi.cpp c-tests/samples.c c-tests/samples_table.c)
    target_include_directories(test_abi_cpp PRIVATE c-tests)
    add_test(NAME abi_cpp COMMAND test_abi_cpp)
    enable_testing()
endif()

if(RUSTCED_BUILD_EXAMPLES)
    rustced_add_consumer(rustced_example_c examples/c/minimal.c)
    rustced_add_consumer(rustced_example_cpp examples/cpp/minimal.cpp)
endif()
