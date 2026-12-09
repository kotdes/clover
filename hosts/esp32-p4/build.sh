#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --manifest-path ffi/Cargo.toml --target riscv32imafc-unknown-none-elf
# Rust ships some C helpers for this target built for soft float, which the linker will not mix with the chip's
# hard float. libgcc has the same functions, so those copies are taken out.
library=ffi/target/riscv32imafc-unknown-none-elf/release/libclover_ffi.a
soft=$(riscv32-esp-elf-readelf -h "$library" |
	awk '/^File:/ { file = $2 } /Flags:/ && !/single-float/ { sub(/.*\(/, "", file); sub(/\)$/, "", file); print file }')
if [ -n "$soft" ]; then
	riscv32-esp-elf-ar d "$library" $soft
fi
./host.sh generated/frame.ppm 1
idf.py "$@" build
