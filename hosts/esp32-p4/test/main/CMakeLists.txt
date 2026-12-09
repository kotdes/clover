idf_component_register(SRCS "main.cpp" INCLUDE_DIRS "." REQUIRES clover_board)

include(${CMAKE_CURRENT_LIST_DIR}/../../components/clover_core/clover.cmake)
set(repository ${CMAKE_CURRENT_LIST_DIR}/../../../..)
clover_bundle(
    ENTRY ${CMAKE_CURRENT_LIST_DIR}/../app.luau
    FONTS ${repository}/assets/fonts/Figtree-Variable.ttf
    ASSETS
        ${repository}/assets/images/gradient.png
        ${repository}/assets/images/gradient.jpg
        ${repository}/assets/images/ring.png
        ${repository}/assets/images/checker.png)
