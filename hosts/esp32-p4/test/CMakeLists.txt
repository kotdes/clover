cmake_minimum_required(VERSION 3.16)
# A project that uses Clover: it names the components, and its main component bundles a program.
set(EXTRA_COMPONENT_DIRS ${CMAKE_CURRENT_LIST_DIR}/../components)
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(clover_test)
