cmake_minimum_required (VERSION 3.24.0)
project (CCExtractor)

include (CTest)

option (WITH_FFMPEG "Build using FFmpeg demuxer and decoder" OFF)
option (WITH_OCR "Build with OCR (Optical Character Recognition) feature" OFF)
option (WITH_HARDSUBX "Build with support for burned-in subtitles" OFF)
option (WITH_SENTENCE_BUFFER_TESTS "Build the Sentence Buffer C tests" OFF)
option (VBI_DEBUG "Enable VBI decoder debug output" OFF)
option (NETWORKING_DEBUG "Enable networking debug output" OFF)

# HARDSUBX requires OCR (tesseract/leptonica) and FFmpeg
if (WITH_HARDSUBX)
  set (WITH_OCR ON CACHE BOOL "OCR required by HARDSUBX" FORCE)
  set (WITH_FFMPEG ON CACHE BOOL "FFmpeg required by HARDSUBX" FORCE)
endif (WITH_HARDSUBX)

if (BUILD_TESTING AND WITH_SENTENCE_BUFFER_TESTS)
  set (WITH_OCR ON)
endif ()

# Version number
set (CCEXTRACTOR_VERSION_MAJOR 0)
set (CCEXTRACTOR_VERSION_MINOR 96)

# Get project directory
get_filename_component(BASE_PROJ_DIR ../ ABSOLUTE)

# GIT_COMMIT_HASH can be injected via -DGIT_COMMIT_HASH=<value> for Homebrew
# or any tarball-based build where no .git directory is present.
# Source builds fall through to git rev-parse automatically.
set(GIT_COMMIT_HASH "" CACHE STRING
    "Build provenance override for tarball-based builds (Homebrew, released source tarball)")

if(GIT_COMMIT_HASH STREQUAL "")
    IF(EXISTS "${BASE_PROJ_DIR}/.git")
        execute_process(
                COMMAND git rev-parse HEAD
                WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}
                OUTPUT_VARIABLE GIT_COMMIT_HASH
                OUTPUT_STRIP_TRAILING_WHITESPACE
        )
    ELSE(EXISTS "${BASE_PROJ_DIR}/.git")
        set(GIT_BRANCH "Unknown")
        set(GIT_COMMIT_HASH "Unknown")
    ENDIF(EXISTS "${BASE_PROJ_DIR}/.git")
endif()

#Get the date
string(TIMESTAMP COMPILATION_DATE %Y-%m-%d)

message(STATUS "Commit : ${GIT_COMMIT_HASH}")
message(STATUS "Compilation Date: ${COMPILATION_DATE}")

# configure a header file to pass some of the CMake settings
# to the source code
configure_file (
  "${PROJECT_SOURCE_DIR}/CCExtractorConfig.h.in"
  "${PROJECT_SOURCE_DIR}/lib_ccx/compile_info_real.h"
  )

add_definitions(-DVERSION_FILE_PRESENT -DFT2_BUILD_LIBRARY -DGPAC_DISABLE_VTT -DGPAC_DISABLE_OD_DUMP -DGPAC_DISABLE_REMOTERY -DNO_GZIP)

if(CMAKE_SIZEOF_VOID_P EQUAL 8)
  add_definitions(-DGPAC_64_BITS)
endif()

include_directories(${PROJECT_SOURCE_DIR})
include_directories(${PROJECT_SOURCE_DIR}/lib_ccx)
include_directories(${PROJECT_SOURCE_DIR}/lib_ccx/zvbi)
include_directories(${PROJECT_SOURCE_DIR}/thirdparty)
include_directories(${PROJECT_SOURCE_DIR}/thirdparty/lib_hash)
include_directories(${PROJECT_SOURCE_DIR}/thirdparty/libpng)

# libpng NEON sources are needed on any arm64/aarch64 target, not just Darwin
if(CMAKE_SYSTEM_PROCESSOR MATCHES "^(arm64|aarch64)$")
  include_directories(${PROJECT_SOURCE_DIR}/thirdparty/libpng/arm)
  aux_source_directory(${PROJECT_SOURCE_DIR}/thirdparty/libpng/arm SOURCEFILE)
endif()

# Check if the operating system is macOS (Darwin)
if(CMAKE_SYSTEM_NAME MATCHES "Darwin")
  if(CMAKE_SYSTEM_PROCESSOR MATCHES "^(arm64|aarch64)$")
    include_directories("/opt/homebrew/include")
  else()
    include_directories("/usr/local/include")
  endif()
endif()

include_directories(${PROJECT_SOURCE_DIR}/thirdparty/zlib)
include_directories(${PROJECT_SOURCE_DIR}/thirdparty/freetype/include)
aux_source_directory(${PROJECT_SOURCE_DIR}/thirdparty/lib_hash/ SOURCEFILE)
aux_source_directory(${PROJECT_SOURCE_DIR}/thirdparty/libpng/ SOURCEFILE)
aux_source_directory(${PROJECT_SOURCE_DIR}/thirdparty/zlib/ SOURCEFILE)
aux_source_directory(${PROJECT_SOURCE_DIR}/lib_ccx/zvbi/ SOURCEFILE)

set(UTF8PROC_SOURCE ${PROJECT_SOURCE_DIR}/thirdparty/utf8proc/utf8proc.c)

set(FREETYPE_SOURCE
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/autofit/autofit.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftbase.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftbbox.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftbdf.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftbitmap.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftcid.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftfntfmt.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftfstype.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftgasp.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftglyph.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftgxval.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftinit.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftlcdfil.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftmm.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftotval.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftpatent.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftpfr.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftstroke.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftsynth.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftsystem.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/fttype1.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/base/ftwinfnt.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/bdf/bdf.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/bzip2/ftbzip2.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/cache/ftcache.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/cff/cff.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/cid/type1cid.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/gzip/ftgzip.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/lzw/ftlzw.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/pcf/pcf.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/pfr/pfr.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/psaux/psaux.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/pshinter/pshinter.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/psnames/psnames.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/raster/raster.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/sfnt/sfnt.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/smooth/smooth.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/truetype/truetype.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/type1/type1.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/type42/type42.c
        ${PROJECT_SOURCE_DIR}/thirdparty/freetype/winfonts/winfnt.c
        )
#Windows specific libraries and linker flags
if(WIN32)
    if(NOT MINGW)
        include_directories ("${PROJECT_SOURCE_DIR}/thirdparty/win_spec_incld/")
    endif()
    include_directories ("${PROJECT_SOURCE_DIR}/thirdparty/win_iconv/")
    aux_source_directory ("${PROJECT_SOURCE_DIR}/thirdparty/win_iconv/" SOURCEFILE)
    set (EXTRA_LIBS ${EXTRA_LIBS} ws2_32 winmm Bcrypt)
else (WIN32)
    # Adding some platform specific library path
    if(UNIX AND NOT APPLE)
        link_directories (/usr/local/lib)
    endif()

    if(APPLE)
        # Homebrew library paths
        link_directories(/usr/local/lib)
        link_directories(/opt/homebrew/lib)
    endif()
endif(WIN32)

if(MSVC)
    set (CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -W3 /wd4005 /wd4996")
else (MSVC)
    set (CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -Wall -Wno-write-strings -g -std=gnu99")
endif(MSVC)

set (CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -D_FILE_OFFSET_BITS=64")

if (VBI_DEBUG)
  add_definitions(-DVBI_DEBUG)
  message(STATUS "VBI debug output enabled")
endif (VBI_DEBUG)

if (NETWORKING_DEBUG)
  add_definitions(-DNETWORKING_DEBUG)
  message(STATUS "Networking debug output enabled")
endif (NETWORKING_DEBUG)
add_subdirectory (lib_ccx)

# ccx is STATIC, so CMake propagates its PRIVATE link libraries to consumers as
# $<LINK_ONLY:...>, pinning the FFmpeg libs before rust/libccx_rust.a. GNU ld
# resolves left to right, so rsmpeg's FFmpeg symbols would already be discarded.
# This file lists every dependency explicitly and owns the order (EXTRA_FFMPEG_LIBS).
set_property (TARGET ccx PROPERTY INTERFACE_LINK_LIBRARIES "")

aux_source_directory(${PROJECT_SOURCE_DIR} SOURCEFILE)
set (EXTRA_LIBS ${EXTRA_LIBS} ccx)
set (EXTRA_LIBS ${EXTRA_LIBS} ${GPAC_LIBRARIES})
# set (EXTRA_LIBS ${EXTRA_LIBS} m)

if (${CMAKE_SYSTEM_NAME} MATCHES "Darwin")
    set (EXTRA_LIBS ${EXTRA_LIBS} iconv)
endif (${CMAKE_SYSTEM_NAME} MATCHES "Darwin")


# Unix-specific system libraries (not available on Windows)
if(NOT WIN32)
    set (EXTRA_LIBS ${EXTRA_LIBS} -lm -lpthread -ldl)
endif()

find_package (PkgConfig)

########################################################
# Build using FFmpeg libraries
########################################################

if (PKG_CONFIG_FOUND AND WITH_FFMPEG)

  pkg_check_modules (AVFORMAT REQUIRED libavformat)
  pkg_check_modules (AVUTIL REQUIRED libavutil)
  pkg_check_modules (AVCODEC REQUIRED libavcodec)
  pkg_check_modules (AVFILTER REQUIRED libavfilter)
  pkg_check_modules (SWSCALE REQUIRED libswscale)
  pkg_check_modules (SWRESAMPLE REQUIRED libswresample)

  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVFORMAT_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVUTIL_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVCODEC_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVFILTER_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${SWSCALE_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${SWRESAMPLE_INCLUDE_DIRS})

  set (CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -DENABLE_FFMPEG")
  set (CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -DENABLE_FFMPEG_MP4")

  # NOTE: FFmpeg libs are added to EXTRA_FFMPEG_LIBS (not EXTRA_LIBS) so we
  # can place them AFTER ccx_rust in the link order. GNU ld processes
  # left-to-right; ccx_rust (containing rsmpeg) references FFmpeg symbols
  # like swr_get_out_samples, so FFmpeg shared libs must come after it.
  # pkg-config may resolve FFmpeg outside the default linker search path (e.g. a
  # vendored prefix via PKG_CONFIG_PATH). Without these dirs the bare -l flags
  # below silently resolve against whatever FFmpeg is installed system-wide,
  # which can be a different major version than the headers we just found.
  link_directories (${AVFORMAT_LIBRARY_DIRS} ${AVUTIL_LIBRARY_DIRS}
                    ${AVCODEC_LIBRARY_DIRS} ${AVFILTER_LIBRARY_DIRS}
                    ${SWSCALE_LIBRARY_DIRS} ${SWRESAMPLE_LIBRARY_DIRS})

  set (EXTRA_FFMPEG_LIBS ${AVFORMAT_LIBRARIES} ${AVUTIL_LIBRARIES}
       ${AVCODEC_LIBRARIES} ${AVFILTER_LIBRARIES} ${SWSCALE_LIBRARIES}
       ${SWRESAMPLE_LIBRARIES})
endif (PKG_CONFIG_FOUND AND WITH_FFMPEG)

########################################################
# Build with OCR using leptonica and tesseract libraries
########################################################

if (PKG_CONFIG_FOUND AND WITH_OCR)

  pkg_check_modules (TESSERACT REQUIRED tesseract)
  pkg_check_modules (LEPTONICA REQUIRED lept)

  set (EXTRA_LIBS ${EXTRA_LIBS} ${TESSERACT_LIBRARIES})
  link_directories(${TESSERACT_LIBRARY_DIRS})
  set (EXTRA_LIBS ${EXTRA_LIBS} ${LEPTONICA_LIBRARIES})
  link_directories(${LEPTONICA_LIBRARY_DIRS})

  set (CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -DENABLE_OCR")
endif (PKG_CONFIG_FOUND AND WITH_OCR)

########################################################
# Build for hardsubx using avformat, avutil, avcodec and
# swscale
########################################################

if (PKG_CONFIG_FOUND AND WITH_HARDSUBX)

  pkg_check_modules (AVFORMAT REQUIRED libavformat)
  pkg_check_modules (AVUTIL REQUIRED libavutil)
  pkg_check_modules (AVCODEC REQUIRED libavcodec)
  pkg_check_modules (AVFILTER REQUIRED libavfilter)
  pkg_check_modules (SWSCALE REQUIRED libswscale)

  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVFORMAT_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVUTIL_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVCODEC_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${AVFILTER_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${SWSCALE_INCLUDE_DIRS})

  set (CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -DENABLE_HARDSUBX")
  pkg_check_modules (TESSERACT REQUIRED tesseract)
  pkg_check_modules (LEPTONICA REQUIRED lept)

  set (EXTRA_LIBS ${EXTRA_LIBS} ${TESSERACT_LIBRARIES})
  link_directories(${TESSERACT_LIBRARY_DIRS})
  set (EXTRA_LIBS ${EXTRA_LIBS} ${LEPTONICA_LIBRARIES})
  link_directories(${LEPTONICA_LIBRARY_DIRS})

  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${TESSERACT_INCLUDE_DIRS})
  set (EXTRA_INCLUDES ${EXTRA_INCLUDES} ${LEPTONICA_INCLUDE_DIRS})
endif (PKG_CONFIG_FOUND AND WITH_HARDSUBX)

add_executable (ccextractor ${SOURCEFILE} ${FREETYPE_SOURCE} ${UTF8PROC_SOURCE})

########################################################
# Build with Rust library
########################################################

if (PKG_CONFIG_FOUND)
  add_subdirectory (rust)
  set (EXTRA_LIBS ${EXTRA_LIBS} ccx_rust)

  # Corrosion places ccx_rust at the absolute end of the link line.
  # On Linux (GNU ld), ccx_rust contains rsmpeg which references FFmpeg
  # symbols like swr_get_out_samples. By adding FFmpeg libs as INTERFACE
  # dependencies of ccx_rust, CMake places them right after ccx_rust.
  if (EXTRA_FFMPEG_LIBS)
    set_property(TARGET ccx_rust APPEND PROPERTY INTERFACE_LINK_LIBRARIES ${EXTRA_FFMPEG_LIBS})
  endif()
endif (PKG_CONFIG_FOUND)

target_link_libraries (ccextractor PRIVATE ${EXTRA_LIBS})
target_include_directories (ccextractor PUBLIC ${EXTRA_INCLUDES})


# ccx_rust (Rust) calls C functions from ccx (like decode_vbi).
# Force the linker to pull these symbols from ccx before processing ccx_rust.
if (NOT WIN32 AND NOT APPLE)
  target_link_options (ccextractor PRIVATE
    -Wl,--undefined=decode_vbi
    -Wl,--undefined=do_cb
    -Wl,--undefined=store_hdcc)
  if (WITH_FFMPEG)
    target_link_options (ccextractor PRIVATE
      -Wl,--undefined=ccx_mp4_process_avc_sample
      -Wl,--undefined=ccx_mp4_process_hevc_sample
      -Wl,--undefined=ccx_mp4_process_cc_packet
      -Wl,--undefined=ccx_mp4_process_tx3g_packet
      -Wl,--undefined=ccx_mp4_flush_tx3g
      -Wl,--undefined=ccx_mp4_report_progress
      -Wl,--undefined=ccx_mp4_vobsub_init
      -Wl,--undefined=ccx_mp4_vobsub_process
      -Wl,--undefined=ccx_mp4_vobsub_free
      -Wl,--undefined=mprint
      -Wl,--undefined=update_decoder_list
      -Wl,--undefined=update_encoder_list)
  endif()
endif()

if (BUILD_TESTING AND WITH_SENTENCE_BUFFER_TESTS)
  pkg_check_modules (CHECK REQUIRED IMPORTED_TARGET check)
  add_executable (ccx_sentence_buffer_test
    ../tests/runtest.c
    ../tests/ccx_encoders_splitbysentence_suite.c
    ${FREETYPE_SOURCE}
    ${UTF8PROC_SOURCE}
  )
  target_include_directories (ccx_sentence_buffer_test PRIVATE ${EXTRA_INCLUDES})
  target_link_libraries (ccx_sentence_buffer_test PRIVATE ${EXTRA_LIBS} PkgConfig::CHECK)
  target_link_options (ccx_sentence_buffer_test PRIVATE $<TARGET_PROPERTY:ccextractor,LINK_OPTIONS>)
  if (NOT WIN32 AND NOT APPLE)
    # Pull in the CLI helpers used by the Rust archive before it is scanned.
    target_link_options (ccx_sentence_buffer_test PRIVATE
      -Wl,--undefined=version
      -Wl,--undefined=set_binary_mode)
  endif ()
  add_test (NAME ccx_sentence_buffer COMMAND ccx_sentence_buffer_test
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/../tests")
endif ()

install (TARGETS ccextractor DESTINATION bin)
