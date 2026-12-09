#pragma once

#include "clover_device.h"

bool touch_start();

// Passes what the finger did since the last call to the device, in pixels of the UI.
void touch_poll(CloverDevice* device, uint32_t width, uint32_t height);
