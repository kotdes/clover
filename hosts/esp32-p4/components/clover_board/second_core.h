#pragma once

#include <cstdint>

bool second_core_start();

void second_core_pair(void (*job)(void* context, uint32_t part), void* context);
