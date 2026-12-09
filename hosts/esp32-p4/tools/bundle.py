#!/usr/bin/env python3
"""Writes the compiled modules, fonts and assets into a C++ file: bundle.py <bytecode directory> <output> <font>... [-- <asset>...]"""
import pathlib
import sys

root, output = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
files = sorted(path for path in root.rglob("*.luac") if path.relative_to(root).parts[0] != "layout")
files.append(root / "layout" / "empty.luac")
lines = ['#include "clover_device.h"', ""]
entries = []
for index, path in enumerate(files):
    name = path.relative_to(root).with_suffix("").as_posix()
    if name == "layout/empty":
        name = "layout/yogalayout"
    data = path.read_bytes()
    lines.append(f"static const unsigned char module_{index}[] = {{{','.join(map(str, data))}}};")
    entries.append(f'    {{"{name}", module_{index}, sizeof module_{index}}},')
lines += ["", "extern const CloverModule clover_modules[] = {", *entries, "};"]
lines.append(f"extern const size_t clover_module_count = {len(entries)};")
font_entries = []
arguments = sys.argv[3:]
assets = arguments[arguments.index("--") + 1 :] if "--" in arguments else []
for index, name in enumerate(arguments[: arguments.index("--")] if "--" in arguments else arguments):
    path = pathlib.Path(name)
    lines.append(f"static const unsigned char font_{index}[] = {{{','.join(map(str, path.read_bytes()))}}};")
    font_entries.append(f'    {{"{path.name}", font_{index}, sizeof font_{index}}},')
lines += ["", "extern const CloverFont clover_fonts[] = {", *font_entries, "};"]
lines.append(f"extern const size_t clover_font_count = {len(font_entries)};")
asset_entries = []
for index, name in enumerate(assets):
    path = pathlib.Path(name)
    lines.append(f"static const unsigned char asset_{index}[] = {{{','.join(map(str, path.read_bytes())) or '0'}}};")
    asset_entries.append(f'    {{"{path.name}", asset_{index}, sizeof asset_{index}}},')
lines += ["", "extern const CloverAsset clover_assets[] = {", *asset_entries, "{nullptr, nullptr, 0}};"]
lines.append(f"extern const size_t clover_asset_count = {len(asset_entries)};")
lines.append("extern const CloverBundle clover_bundle = {clover_modules, clover_module_count, clover_fonts, clover_font_count, clover_assets, clover_asset_count};")
output.write_text("\n".join(lines) + "\n")
