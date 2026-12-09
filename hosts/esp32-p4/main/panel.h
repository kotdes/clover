#pragma once

#include <cstdint>

constexpr uint32_t kPanelWidth = 480;
constexpr uint32_t kPanelHeight = 800;

// The screen shows one buffer while the next frame is drawn in the other.
// Returns the buffer to draw in, or null.
uint16_t* panel_start();

// The buffer to draw the next frame in. It holds the frame on screen, so that only what changed needs drawing.
uint16_t* panel_back();

// The buffer on screen.
const uint16_t* panel_front();

// Shows the back buffer from the next refresh, once rows y0 up to y1 and columns x0 up to x1 of it have been drawn.
bool panel_show(int32_t x0, int32_t y0, int32_t x1, int32_t y1);

void panel_light();
