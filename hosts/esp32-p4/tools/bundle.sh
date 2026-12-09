#!/bin/sh
# bundle.sh <entry.luau> <output.cpp> [--font file]... [--asset file]... [--lib name=directory]...
# Compiles the program and writes it, its fonts and its assets into a C++ file for the firmware. Icons from
# assets/icons that the source names are added on their own.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root="$here/../../.."
entry=$1
output=$2
shift 2
fonts=""
files=""
libs=""
while [ $# -gt 0 ]; do
	case "$1" in
	--font) fonts="$fonts $2" ;;
	--asset) files="$files $2" ;;
	--lib) libs="$libs $2" ;;
	*) echo "bundle.sh: unknown option $1" >&2; exit 1 ;;
	esac
	shift 2
done
work=$(dirname "$output")/clover-bundle
cargo build --release --manifest-path "$root/Cargo.toml"
rm -rf "$work"
mkdir -p "$work/source/layout"
cp -R "$root/src/luau/ui" "$root/src/luau/state" "$root/src/luau/draw" "$root/src/luau/components" "$work/source/"
cp "$entry" "$work/source/main.luau"
for lib in $libs; do
	cp -R "${lib#*=}/." "$work/source/${lib%%=*}"
done
echo "return {}" >"$work/source/layout/empty.luau"
"$root/target/release/clover" compile "$work/source" "$work/bytecode"
for name in $(grep -rohE '"[a-z0-9-]+(@[0-9]+)?"' "$work/source" | tr -d '"' | sort -u); do
	[ -f "$root/assets/icons/$name.svg" ] && files="$files $root/assets/icons/$name.svg"
done
python3 "$here/bundle.py" "$work/bytecode" "$output" $fonts -- $files
