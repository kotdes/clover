# The Luau VM, from the same source that the desktop host builds, so that bytecode matches.
if(CMAKE_BUILD_EARLY_EXPANSION)
    idf_component_register()
    return()
endif()

execute_process(
    COMMAND cargo metadata --format-version 1 --locked
    WORKING_DIRECTORY ${CMAKE_CURRENT_LIST_DIR}/../../../..
    OUTPUT_VARIABLE metadata
    COMMAND_ERROR_IS_FATAL ANY)
string(REGEX MATCH "\"manifest_path\":\"([^\"]*/luau0-src-[^\"/]*)/Cargo.toml\"" found "${metadata}")
if(NOT found)
    message(FATAL_ERROR "luau0-src is not among the workspace's dependencies")
endif()
set(luau ${CMAKE_MATCH_1}/luau)

file(GLOB sources ${luau}/VM/src/*.cpp ${luau}/Common/src/*.cpp)
idf_component_register(
    SRCS ${sources}
    INCLUDE_DIRS ${luau}/VM/include ${luau}/Common/include
    PRIV_INCLUDE_DIRS ${luau}/VM/src)
target_compile_definitions(${COMPONENT_LIB} PUBLIC
    LUAI_MAXCSTACK=1000000 LUA_VECTOR_SIZE=3 "LUA_API=extern \"C\"")
target_compile_options(${COMPONENT_LIB} PRIVATE -O2 -Wno-error -include climits)
