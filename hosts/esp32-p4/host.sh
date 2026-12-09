#!/bin/sh
# host.sh <app.luau> [picture.ppm [steps]] [--font file]... [--asset file]...  (the options come after both)
# Runs the device code on this computer, with no screen, and writes the last frame as a picture. The program,
# fonts and assets are the same ones clover_bundle() would send to the board.
set -eu
cd "$(dirname "$0")"
app=$1
picture=${2:-}
steps=${3:-}
shift $(($# < 3 ? $# : 3))
mkdir -p generated
tools/bundle.sh "$app" "$PWD/generated/modules.cpp" "$@"
cargo build --release --manifest-path ffi/Cargo.toml
luau=$(cargo metadata --format-version 1 --locked --manifest-path ../../Cargo.toml |
	python3 -c 'import json,sys,os; print(next(os.path.dirname(p["manifest_path"]) for p in json.load(sys.stdin)["packages"] if p["name"] == "luau0-src"))')/luau
mkdir -p generated/host
defines='-DLUAI_MAXCSTACK=1000000 -DLUA_VECTOR_SIZE=3'
for source in "$luau"/VM/src/*.cpp "$luau"/Common/src/*.cpp; do
	c++ -std=c++17 -O2 -w -c "$source" -o "generated/host/$(basename "$source" .cpp).o" \
		$defines '-DLUA_API=extern "C"' \
		-I"$luau/VM/include" -I"$luau/VM/src" -I"$luau/Common/include" &
done
wait
c++ -std=c++17 -O2 -Wall host.cpp components/clover_device/clover_device.cpp generated/modules.cpp generated/host/*.o \
	'-DLUA_API=extern "C"' $defines -Icomponents/clover_device/include -Icomponents/clover_core/include \
	-I"$luau/VM/include" -I"$luau/Common/include" ffi/target/release/libclover_ffi.a -o generated/host/clover-device
generated/host/clover-device ${picture:+"$picture"} ${steps:+"$steps"}
