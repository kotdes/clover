#!/usr/bin/env python3
"""Writes the compiled modules and the fonts into a C++ file: bundle.py <bytecode directory> <output> <font>..."""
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
for index, name in enumerate(sys.argv[3:]):
    path = pathlib.Path(name)
    lines.append(f"static const unsigned char font_{index}[] = {{{','.join(map(str, path.read_bytes()))}}};")
    font_entries.append(f'    {{"{path.name}", font_{index}, sizeof font_{index}}},')
lines += ["", "extern const CloverFont clover_fonts[] = {", *font_entries, "};"]
lines.append(f"extern const size_t clover_font_count = {len(font_entries)};")
output.write_text("\n".join(lines) + "\n")
