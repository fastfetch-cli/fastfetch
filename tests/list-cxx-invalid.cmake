execute_process(
    COMMAND "${CMAKE_COMMAND}" --build "${BUILD_DIR}" --target "${TARGET}" --config "${CONFIG}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(result EQUAL 0)
    message(FATAL_ERROR "${TARGET} unexpectedly compiled")
endif()
if(NOT "${output}${error}" MATCHES "FFlist requires an unqualified, trivially managed, normally aligned element")
    message(FATAL_ERROR "${TARGET} failed for an unexpected reason:\n${output}${error}")
endif()
