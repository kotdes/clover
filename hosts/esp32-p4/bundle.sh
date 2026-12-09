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
assets=""
for name in $(grep -rohE '"[a-z0-9-]+(@[0-9]+)?"' generated/source | tr -d '"' | sort -u); do
	[ -f "$root/assets/icons/$name.svg" ] && assets="$assets $root/assets/icons/$name.svg"
done
if [ -d "apps/${CLOVER_APP:-tasks}.assets" ]; then
	for file in "apps/${CLOVER_APP:-tasks}.assets"/*; do assets="$assets $file"; done
fi
python3 bundle.py generated/bytecode generated/modules.cpp $fonts -- $assets
