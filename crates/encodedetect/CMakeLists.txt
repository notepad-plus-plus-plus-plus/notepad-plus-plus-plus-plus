######## EncodeDetect — native character encoding detection ########
#
# Builds the Rust native libraries via cargo and installs a consumable
# package. Two shared objects are produced from one engine:
#
#   libtextdetect  the PRIMARY native library: the textdetect_* C API
#                  plus the uchardet_* compatibility symbols
#                  (SONAME libtextdetect.so.0 / textdetect.dll)
#
#   libuchardet    the DROP-IN uchardet replacement: exactly upstream's
#                  twelve uchardet_* symbols, upstream's SONAME
#                  (libuchardet.so.0 / uchardet.dll)
#
# Installed layout:
#
#   <prefix>/include/textdetect.h               (#include <textdetect.h>)
#   <prefix>/include/uchardet.h                 (#include <uchardet.h>)
#   <prefix>/include/uchardet/uchardet.h        (upstream include layout)
#   <prefix>/lib/libtextdetect.so.0.0.1 (+ .so.0, .so)      Linux
#   <prefix>/lib/libuchardet.so.0.0.1  (+ .so.0, .so)       Linux
#   <prefix>/lib/libtextdetect.a / libuchardet.a             static
#   <prefix>/bin/textdetect.dll + <prefix>/lib/textdetect.lib   Windows
#   <prefix>/bin/uchardet.dll   + <prefix>/lib/uchardet.lib     Windows
#   <prefix>/lib/cmake/EncodeDetect/EncodeDetectConfig.cmake
#       (EncodeDetect::EncodeDetect, EncodeDetect::EncodeDetectStatic,
#        EncodeDetect::uchardet, EncodeDetect::uchardetStatic)
#   <prefix>/lib/pkgconfig/textdetect.pc
#   <prefix>/lib/pkgconfig/uchardet.pc
#
# Consumers only need find_package(EncodeDetect) — no Rust toolchain, no
# knowledge of the workspace layout.
#
# Options:
#   TEXTDETECT_BUILD_TESTS    build the C/C++ test consumers (default ON)
#   TEXTDETECT_BUILD_EXAMPLES build the example consumers (default OFF)
#   TEXTDETECT_SHARED         link tests against the shared libraries (default ON)
#
cmake_minimum_required(VERSION 3.16)

project(EncodeDetect
    VERSION 0.8.0
    DESCRIPTION "EncodeDetect — character encoding detection with a uchardet-compatible C ABI"
    LANGUAGES C CXX)

include(GNUInstallDirs)
include(CMakePackageConfigHelpers)

set(TEXTDETECT_SOVERSION 0)        # libtextdetect.so.0
set(TEXTDETECT_UCHARDET_SOVERSION 0)  # matches upstream uchardet's SOVERSION
set(TEXTDETECT_DRV_VERSION 0.0.1)  # real file version (project version)

######## Find cargo and build the native libraries ########

find_program(CARGO_EXECUTABLE NAMES cargo DOC "The cargo executable")
if(NOT CARGO_EXECUTABLE)
    message(FATAL_ERROR
        "cargo was not found. Building EncodeDetect's native libraries \
requires a Rust toolchain; install one from https://rustup.rs or set \
CARGO_EXECUTABLE.")
endif()

set(TEXTDETECT_CARGO_TARGET_DIR "${CMAKE_CURRENT_SOURCE_DIR}/target"
    CACHE PATH "Cargo target directory (must match CARGO_TARGET_DIR if you set that env var)")

# One cargo invocation builds both cdylibs and both staticlibs.
# CARGO_TARGET_DIR is pinned to TEXTDETECT_CARGO_TARGET_DIR so the build
# lands where the BYPRODUCTS and install steps expect it: inside the
# unified NotepadRust workspace cargo would otherwise walk up to the
# repository-root target directory.
add_custom_target(textdetect_native
    COMMAND ${CMAKE_COMMAND} -E env CARGO_TARGET_DIR=${TEXTDETECT_CARGO_TARGET_DIR}
        ${CARGO_EXECUTABLE} build --release
        -p encode-detect-capi -p uchardet-compat
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}
    COMMENT "Building EncodeDetect native libraries (cargo, release)"
    VERBATIM
    BYPRODUCTS
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/libtextdetect.so"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/libtextdetect.a"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/textdetect.dll"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/textdetect.dll.lib"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/libtextdetect.dll.a"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/textdetect.lib"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/libuchardet.so"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/libuchardet.a"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/uchardet.dll"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/uchardet.dll.lib"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/libuchardet.dll.a"
        "${TEXTDETECT_CARGO_TARGET_DIR}/release/uchardet.lib")

# The cdylibs' sonames are libtextdetect.so.0 and libuchardet.so.0;
# expose them in the cargo target directory so rpath-linked in-tree
# test binaries resolve to OUR libraries (CI runners may carry a
# system libuchardet that would otherwise satisfy the soname first).
if(NOT WIN32)
    add_custom_command(TARGET textdetect_native POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E create_symlink
            "libtextdetect.so"
            "${TEXTDETECT_CARGO_TARGET_DIR}/release/libtextdetect.so.0"
        COMMAND ${CMAKE_COMMAND} -E create_symlink
            "libuchardet.so"
            "${TEXTDETECT_CARGO_TARGET_DIR}/release/libuchardet.so.0"
        COMMENT "Exposing sonames in the cargo target dir")
endif()

# Locate the artifacts produced by cargo for this platform, separately
# for the primary (textdetect) and compatibility (uchardet) libraries.
function(textdetect_find_artifacts prefix libname)
    set(dir "${TEXTDETECT_CARGO_TARGET_DIR}/release")
    set(shared "")
    set(imp "")
    set(static "")
    set(dll "")
    if(WIN32)
        if(EXISTS "${dir}/${libname}.dll")
            set(dll "${dir}/${libname}.dll")
        endif()
        foreach(candidate ${libname}.dll.lib lib${libname}.dll.a ${libname}.lib)
            if(EXISTS "${dir}/${candidate}")
                set(imp "${dir}/${candidate}")
                break()
            endif()
        endforeach()
        # MSVC names the static library like the import library; a
        # bare ${libname}.lib that is not the import library is the
        # staticlib.
        if(EXISTS "${dir}/${libname}.lib" AND NOT imp STREQUAL "${dir}/${libname}.lib")
            set(static "${dir}/${libname}.lib")
        elseif(EXISTS "${dir}/lib${libname}.a")
            set(static "${dir}/lib${libname}.a")
        endif()
    else()
        if(EXISTS "${dir}/lib${libname}.so")
            set(shared "${dir}/lib${libname}.so")
        elseif(EXISTS "${dir}/lib${libname}.dylib")
            set(shared "${dir}/lib${libname}.dylib")
        endif()
        if(EXISTS "${dir}/lib${libname}.a")
            set(static "${dir}/lib${libname}.a")
        endif()
    endif()
    set(${prefix}_SHARED_LIB "${shared}" PARENT_SCOPE)
    set(${prefix}_IMPORT_LIB "${imp}" PARENT_SCOPE)
    set(${prefix}_STATIC_LIB "${static}" PARENT_SCOPE)
    set(${prefix}_DLL "${dll}" PARENT_SCOPE)
endfunction()

textdetect_find_artifacts(TEXTDETECT textdetect)
textdetect_find_artifacts(TEXTDETECT_UCHARDET uchardet)

if(NOT TEXTDETECT_SHARED_LIB AND NOT TEXTDETECT_DLL AND NOT TEXTDETECT_STATIC_LIB
    AND NOT TEXTDETECT_UCHARDET_SHARED_LIB AND NOT TEXTDETECT_UCHARDET_DLL
    AND NOT TEXTDETECT_UCHARDET_STATIC_LIB)
    # Artifacts not built yet (fresh checkout): they appear after the
    # textdetect_native target builds. The install rules and test
    # targets below use build-order dependencies, so a plain
    # `cmake --build` followed by a re-run of this script works.
    message(STATUS
        "EncodeDetect native artifacts not present yet; they will be \
built by the 'textdetect_native' target. Re-run cmake after building \
if tests fail to configure.")
endif()

######## Interface library for in-tree consumers ########

# Header-only interface target; the library to link is chosen per
# consumer below.
add_library(textdetect_headers INTERFACE)
target_include_directories(textdetect_headers INTERFACE
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
    $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>)

######## Install rules ########

# Headers: the primary <textdetect.h>, plus the uchardet
# compatibility header at both the top-level <uchardet.h> path and the
# upstream-style <uchardet/uchardet.h> path.
install(FILES include/textdetect.h
    DESTINATION ${CMAKE_INSTALL_INCLUDEDIR})
install(FILES include/uchardet.h
    DESTINATION ${CMAKE_INSTALL_INCLUDEDIR})
install(FILES include/uchardet.h
    DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}/uchardet)

# Libraries. On Linux/macOS the versioned shared-library layout is
# created here (real file + soname symlink + dev symlink); on Windows
# the DLL goes to bin/ and the import library to lib/.
function(textdetect_install_shared libname soversion drv_version
                                   shared_lib import_lib dll)
    if(NOT shared_lib AND NOT dll)
        return()
    endif()
    if(WIN32)
        install(FILES ${dll} DESTINATION ${CMAKE_INSTALL_BINDIR})
        install(FILES ${import_lib}
            DESTINATION ${CMAKE_INSTALL_LIBDIR}
            RENAME ${libname}.lib)
    else()
        set(_dir "${CMAKE_CURRENT_BINARY_DIR}/install-lib/${libname}")
        add_custom_command(TARGET textdetect_native POST_BUILD
            COMMAND ${CMAKE_COMMAND} -E make_directory "${_dir}"
            COMMAND ${CMAKE_COMMAND} -E copy_if_different
                "${TEXTDETECT_CARGO_TARGET_DIR}/release/lib${libname}.so"
                "${_dir}/lib${libname}.so.${drv_version}"
            COMMAND ${CMAKE_COMMAND} -E create_symlink
                "lib${libname}.so.${drv_version}"
                "${_dir}/lib${libname}.so.${soversion}"
            COMMAND ${CMAKE_COMMAND} -E create_symlink
                "lib${libname}.so.${soversion}"
                "${_dir}/lib${libname}.so"
            COMMENT "Preparing versioned lib${libname}.so install layout")
        install(DIRECTORY "${_dir}/"
            DESTINATION ${CMAKE_INSTALL_LIBDIR}
            FILES_MATCHING PATTERN "lib${libname}.so*")
    endif()
endfunction()

textdetect_install_shared(textdetect
    ${TEXTDETECT_SOVERSION} ${TEXTDETECT_DRV_VERSION}
    "${TEXTDETECT_SHARED_LIB}" "${TEXTDETECT_IMPORT_LIB}" "${TEXTDETECT_DLL}")

textdetect_install_shared(uchardet
    ${TEXTDETECT_UCHARDET_SOVERSION} ${TEXTDETECT_DRV_VERSION}
    "${TEXTDETECT_UCHARDET_SHARED_LIB}" "${TEXTDETECT_UCHARDET_IMPORT_LIB}"
    "${TEXTDETECT_UCHARDET_DLL}")

# Static libraries. On MSVC renamed to avoid colliding with the shared
# import libraries.
if(TEXTDETECT_STATIC_LIB)
    if(WIN32)
        install(FILES ${TEXTDETECT_STATIC_LIB}
            DESTINATION ${CMAKE_INSTALL_LIBDIR} RENAME textdetect_static.lib)
    else()
        install(FILES ${TEXTDETECT_STATIC_LIB}
            DESTINATION ${CMAKE_INSTALL_LIBDIR})
    endif()
endif()
if(TEXTDETECT_UCHARDET_STATIC_LIB)
    if(WIN32)
        install(FILES ${TEXTDETECT_UCHARDET_STATIC_LIB}
            DESTINATION ${CMAKE_INSTALL_LIBDIR} RENAME uchardet_static.lib)
    else()
        install(FILES ${TEXTDETECT_UCHARDET_STATIC_LIB}
            DESTINATION ${CMAKE_INSTALL_LIBDIR})
    endif()
endif()

# pkg-config files, generated at INSTALL time so that
# `cmake --install --prefix ...` produces correct absolute paths (the
# configure-time prefix may differ from the install-time one).
install(CODE "
    set(TEXTDETECT_PC_VERSION \"${PROJECT_VERSION}\")
    set(TEXTDETECT_PC_LIBDIR \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}\")
    set(TEXTDETECT_PC_INCLUDEDIR \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_INCLUDEDIR}\")
    file(MAKE_DIRECTORY
        \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}/pkgconfig\")
    configure_file(\"${CMAKE_CURRENT_SOURCE_DIR}/cmake/textdetect.pc.in\"
        \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}/pkgconfig/textdetect.pc\"
        @ONLY)
    configure_file(\"${CMAKE_CURRENT_SOURCE_DIR}/cmake/uchardet.pc.in\"
        \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/${CMAKE_INSTALL_LIBDIR}/pkgconfig/uchardet.pc\"
        @ONLY)
")

# License texts (MPL 1.1 §3.1/3.2 notice duty for binary
# distributions of the MPL-covered data tables).
install(FILES
    "${CMAKE_CURRENT_SOURCE_DIR}/../../LICENSE-MIT"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../LICENSE-APACHE"
    LICENSE-MPL-1.1
    THIRD-PARTY-NOTICES.md
    DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/textdetect)

# CMake package config.
configure_package_config_file(
    cmake/EncodeDetectConfig.cmake.in
    "${CMAKE_CURRENT_BINARY_DIR}/EncodeDetectConfig.cmake"
    INSTALL_DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/EncodeDetect)
write_basic_package_version_file(
    "${CMAKE_CURRENT_BINARY_DIR}/EncodeDetectConfigVersion.cmake"
    VERSION ${PROJECT_VERSION}
    COMPATIBILITY AnyNewerVersion)
install(FILES
    "${CMAKE_CURRENT_BINARY_DIR}/EncodeDetectConfig.cmake"
    "${CMAKE_CURRENT_BINARY_DIR}/EncodeDetectConfigVersion.cmake"
    DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/EncodeDetect)

######## In-tree C/C++ test consumers ########

option(TEXTDETECT_BUILD_TESTS "Build the C/C++ test consumers" ON)
option(TEXTDETECT_BUILD_EXAMPLES "Build the example consumers" OFF)
option(TEXTDETECT_SHARED "Link tests against the shared libraries" ON)

# textdetect_add_consumer(<target> PRIMARY|UCHARDET <sources>...)
function(textdetect_add_consumer target api)
    add_executable(${target} ${ARGN})
    add_dependencies(${target} textdetect_native)
    target_link_libraries(${target} PRIVATE textdetect_headers)
    if(api STREQUAL "UCHARDET")
        set(_shared "${TEXTDETECT_UCHARDET_SHARED_LIB}")
        set(_imp "${TEXTDETECT_UCHARDET_IMPORT_LIB}")
        set(_static "${TEXTDETECT_UCHARDET_STATIC_LIB}")
        set(_dll "${TEXTDETECT_UCHARDET_DLL}")
    else()
        set(_shared "${TEXTDETECT_SHARED_LIB}")
        set(_imp "${TEXTDETECT_IMPORT_LIB}")
        set(_static "${TEXTDETECT_STATIC_LIB}")
        set(_dll "${TEXTDETECT_DLL}")
    endif()
    if(TEXTDETECT_SHARED AND (_shared OR _dll))
        if(WIN32)
            target_link_libraries(${target} PRIVATE ${_imp})
            # Run-time DLL lookup: put the DLL next to the executable.
            add_custom_command(TARGET ${target} POST_BUILD
                COMMAND ${CMAKE_COMMAND} -E copy_if_different
                    "${_dll}" "$<TARGET_FILE_DIR:${target}>")
        else()
            target_link_libraries(${target} PRIVATE ${_shared})
            set_target_properties(${target} PROPERTIES
                BUILD_RPATH "${TEXTDETECT_CARGO_TARGET_DIR}/release")
        endif()
    elseif(_static)
        target_link_libraries(${target} PRIVATE ${_static})
    else()
        message(FATAL_ERROR
            "No EncodeDetect native library found; build textdetect_native first.")
    endif()
endfunction()

if(TEXTDETECT_BUILD_TESTS AND EXISTS ${CMAKE_CURRENT_SOURCE_DIR}/c-tests)
    # Primary textdetect_* API consumers.
    textdetect_add_consumer(test_td PRIMARY
        c-tests/test_td.c c-tests/samples.c c-tests/samples_table.c)
    target_include_directories(test_td PRIVATE c-tests)
    add_test(NAME td_c COMMAND test_td)

    textdetect_add_consumer(test_td_cpp PRIMARY
        c-tests/test_td.cpp c-tests/samples.c c-tests/samples_table.c)
    target_include_directories(test_td_cpp PRIVATE c-tests)
    add_test(NAME td_cpp COMMAND test_td_cpp)

    # uchardet_* compatibility API consumers.
    textdetect_add_consumer(test_abi UCHARDET
        c-tests/test_abi.c c-tests/samples.c c-tests/samples_table.c)
    target_include_directories(test_abi PRIVATE c-tests)
    add_test(NAME abi_c COMMAND test_abi)

    textdetect_add_consumer(test_abi_cpp UCHARDET
        c-tests/test_abi.cpp c-tests/samples.c c-tests/samples_table.c)
    target_include_directories(test_abi_cpp PRIVATE c-tests)
    add_test(NAME abi_cpp COMMAND test_abi_cpp)
    enable_testing()
endif()

if(TEXTDETECT_BUILD_EXAMPLES)
    textdetect_add_consumer(textdetect_example_c PRIMARY examples/c/minimal.c)
    textdetect_add_consumer(textdetect_example_cpp PRIMARY examples/cpp/minimal.cpp)
    textdetect_add_consumer(textdetect_example_uchardet UCHARDET
        examples/c/uchardet_compat.c)
endif()
