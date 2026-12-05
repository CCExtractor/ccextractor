# The sample's first caption starts at second 1, frame 12. Shift it
# near the end of the second at each rate and inspect the actual output.
function(check_frame rate delay expected)
  foreach(format scc ccd)
    set(output "${CMAKE_CURRENT_BINARY_DIR}/scc-final-frame-${rate}.${format}")
    execute_process(
      COMMAND "${CCEXTRACTOR}" --scc-framerate "${rate}" --delay "${delay}"
              "--out=${format}" "${CMAKE_CURRENT_LIST_DIR}/samples/scc_23_976.scc" -o "${output}"
      COMMAND_ERROR_IS_FATAL ANY
      OUTPUT_QUIET
    )
    file(STRINGS "${output}" cues REGEX "^00:00:")
    list(GET cues 0 first_cue)
    if(NOT first_cue MATCHES "^00:00:01:${expected}[ \t]")
      message(FATAL_ERROR "${format} at ${rate} fps: expected frame ${expected}, got ${first_cue}")
    endif()
  endforeach()
endfunction()

check_frame(29.97 590 29)
check_frame(23.976 490 23)
check_frame(30 590 29)
check_frame(25 510 24)
check_frame(24 490 23)
