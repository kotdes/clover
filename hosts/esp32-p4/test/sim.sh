#!/bin/sh
# sim.sh [emulated seconds]    run, then save the screen as build-sim/screen.png
# sim.sh --web [port]          show the screen in a browser

set -eu
cd "$(dirname "$0")"
simulator=${ESP32SIM:-$HOME/Git/esp32sim/esp32sim-p4}
[ -x "$simulator" ] || { echo "no simulator at $simulator: set ESP32SIM" >&2; exit 1; }

web=${ESP32SIM_WEB:-$HOME/Git/esp32sim-src/web}
if [ "${1:-}" = "--web" ] && [ ! -f "$web/run.html" ]; then
	echo "no web page at $web: git clone https://github.com/mikroverk/esp32sim ~/Git/esp32sim-src" >&2
	exit 1
fi

if ! command -v idf.py >/dev/null 2>&1; then
	export IDF_PATH="${IDF_PATH:-$HOME/esp/esp-idf}"
	. "$IDF_PATH/export.sh" >/dev/null
fi

export CLOVER_SCREEN="480 320 1"
mkdir -p build-sim
idf.py -B build-sim -DCLOVER_SIM_LCD35=1 build >build-sim/sim-build.log 2>&1 ||
	{ tail -30 build-sim/sim-build.log >&2; exit 1; }

run() {
	"$simulator" --board waveshare-p4-lcd35 --flash-mb 32 --psram-mb 32 \
		--bootloader build-sim/bootloader/bootloader.bin --ptable build-sim/partition_table/partition-table.bin \
		--app build-sim/clover_test.bin --elf build-sim/clover_test.elf --no-dump "$@"
}

if [ "${1:-}" = "--web" ]; then
	port=${2:-8766}
	echo "screen: http://127.0.0.1:$port/"
	run --web "$port" --web-dir "$web"
	exit
fi

expected=$(./host.sh generated/frame.ppm 2>/dev/null | sed -n 's/^frame checksum: //p')
run --max-seconds "${1:-18}" --tft-png build-sim/screen.png 2>&1 | tee build-sim/sim.log

actual=$(tr -d '\r' <build-sim/sim.log | sed -n 's/^frame checksum: //p')
echo

if [ -f build-sim/screen.png ] && command -v sips >/dev/null 2>&1; then
	sips -r 270 build-sim/screen.png >/dev/null
fi
echo "screen: $(pwd)/build-sim/screen.png"
if [ -z "$actual" ]; then
	echo "no checksum from the simulator: it stopped early or the app failed" >&2
	exit 1
fi
if [ "$actual" != "$expected" ]; then
	echo "frames differ: simulator $actual, this computer $expected" >&2
	exit 1
fi
echo "frames match: $actual"
