#!/bin/sh
set -eu
cd "$(dirname "$0")"
root=../..
fonts="$root/assets/fonts/Allo-Regular.otf $root/assets/fonts/Allo-Medium.otf"
for font in $fonts; do
	[ -f "$font" ] || { echo "missing font: $font" >&2; exit 1; }
done
cargo build --release --manifest-path "$root/Cargo.toml"
rm -rf generated
mkdir -p generated/source/layout
cp -R "$root/src/luau/ui" "$root/src/luau/state" "$root/src/luau/draw" "$root/src/luau/components" generated/source/
app="apps/${CLOVER_APP:-tasks}.luau"
cp "$app" generated/source/main.luau
if grep -q '@pantheon\|Figtree' "$app"; then
	pantheon="${PANTHEON:-$root/../pantheon-clover}"
	cp -R "$pantheon/src" generated/source/pantheon
	fonts="$fonts $pantheon/assets/fonts/Figtree-Variable.ttf"
fi
echo "return {}" >generated/source/layout/empty.luau
"$root/target/release/clover" compile generated/source generated/bytecode
python3 bundle.py generated/bytecode generated/modules.cpp $fonts
