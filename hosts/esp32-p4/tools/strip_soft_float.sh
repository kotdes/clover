#!/bin/sh
set -eu
library=$1
soft=$(riscv32-esp-elf-readelf -h "$library" |
	awk '/^File:/ { file = $2 } /Flags:/ && !/single-float/ { sub(/.*\(/, "", file); sub(/\)$/, "", file); print file }')
if [ -n "$soft" ]; then
	riscv32-esp-elf-ar d "$library" $soft
fi
