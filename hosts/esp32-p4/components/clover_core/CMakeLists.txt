idf_component_register(INCLUDE_DIRS include)
set(library ${CMAKE_CURRENT_LIST_DIR}/../../ffi/target/riscv32imafc-unknown-none-elf/release/libclover_ffi.a)
add_prebuilt_library(clover_ffi ${library} REQUIRES newlib)
target_link_libraries(${COMPONENT_LIB} INTERFACE clover_ffi)
