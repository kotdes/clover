#!/bin/sh
# Compiles the Luau to bytecode with the desktop host, then builds the firmware. Source ESP-IDF's export.sh first.
set -eu
cd "$(dirname "$0")"
root=../..
cargo build --release --manifest-path "$root/Cargo.toml"
rm -rf generated
mkdir -p generated/source
cp main/bench.luau generated/source/
"$root/target/release/clover" compile generated/source generated/bytecode
idf.py build "$@"
