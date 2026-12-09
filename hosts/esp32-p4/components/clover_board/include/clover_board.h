#pragma once

#include "clover_device.h"

#ifdef __cplusplus
extern "C" {
#endif

// Starts the screen, touch and Clover on the Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3 and draws the program bundled
// with clover_bundle() until it stops. Call it from app_main last: it does not return while the program runs.
void clover_board_run(const CloverBundle* bundle);

// Defined by clover_bundle().
extern const CloverBundle clover_bundle;

#ifdef __cplusplus
}
#endif
