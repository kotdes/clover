#pragma once

#include <cstddef>
#include <cstdint>

bool ppa_turn_start(uint16_t* frame, uint32_t width, uint32_t height);

bool ppa_turn(const uint16_t* pixels, uint32_t width, uint32_t height, uint32_t x, uint32_t y, uint32_t turns);

uint32_t ppa_turn_count();
