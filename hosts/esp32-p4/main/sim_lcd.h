#pragma once

#include <cstdint>

constexpr uint32_t kSimLcdWidth = 320;
constexpr uint32_t kSimLcdHeight = 480;

bool sim_lcd_start();

bool sim_lcd_show(const uint16_t* frame, uint32_t x0, uint32_t y0, uint32_t x1, uint32_t y1);
