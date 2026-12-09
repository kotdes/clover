# Include this from a project's main component, after idf_component_register:
#
#   include(${CLOVER}/hosts/esp32-p4/components/clover_core/clover.cmake)
#   clover_bundle(ENTRY ${CMAKE_CURRENT_LIST_DIR}/app.luau FONTS ... ASSETS ... LIBS name=directory)
#
# ENTRY is the program's first Luau file. FONTS and ASSETS are files; each asset is found by its file name.
function(clover_bundle)
    cmake_parse_arguments(BUNDLE "" "ENTRY" "FONTS;ASSETS;LIBS" ${ARGN})
    set(tools ${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../../tools)
    set(source ${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../../../../src/luau)
    set(output ${CMAKE_CURRENT_BINARY_DIR}/clover_bundle.cpp)
    set(arguments)
    foreach(font ${BUNDLE_FONTS})
        list(APPEND arguments --font ${font})
    endforeach()
    foreach(asset ${BUNDLE_ASSETS})
        list(APPEND arguments --asset ${asset})
    endforeach()
    foreach(lib ${BUNDLE_LIBS})
        list(APPEND arguments --lib ${lib})
    endforeach()
    file(GLOB_RECURSE luau ${source}/*.luau)
    add_custom_command(
        OUTPUT ${output}
        COMMAND sh ${tools}/bundle.sh ${BUNDLE_ENTRY} ${output} ${arguments}
        DEPENDS ${BUNDLE_ENTRY} ${BUNDLE_FONTS} ${BUNDLE_ASSETS} ${luau} ${tools}/bundle.sh ${tools}/bundle.py
        COMMENT "Bundling the Clover program"
        VERBATIM)
    target_sources(${COMPONENT_LIB} PRIVATE ${output})
endfunction()
