idf_component_register(INCLUDE_DIRS include)

# The Rust half is built with cargo into a static library. Rust ships some C helpers for this target built for
# soft float, which the linker will not mix with the chip's hard float; libgcc has the same functions, so those
# copies are taken out.
set(ffi ${CMAKE_CURRENT_LIST_DIR}/../../ffi)
set(library ${ffi}/target/riscv32imafc-unknown-none-elf/release/libclover_ffi.a)
file(GLOB_RECURSE ffi_sources ${ffi}/src/*.rs ${ffi}/Cargo.toml ${ffi}/Cargo.lock ${CMAKE_CURRENT_LIST_DIR}/../../../../core/src/*.rs)
add_custom_command(
    OUTPUT ${library}
    COMMAND cargo build --release --manifest-path ${ffi}/Cargo.toml --target riscv32imafc-unknown-none-elf
    COMMAND sh ${CMAKE_CURRENT_LIST_DIR}/../../tools/strip_soft_float.sh ${library}
    DEPENDS ${ffi_sources}
    COMMENT "Building clover-ffi with cargo"
    VERBATIM)
add_custom_target(clover_ffi_build DEPENDS ${library})
add_prebuilt_library(clover_ffi ${library} REQUIRES newlib)
add_dependencies(clover_ffi clover_ffi_build)
target_link_libraries(${COMPONENT_LIB} INTERFACE clover_ffi)
