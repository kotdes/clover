#pragma once

#include <stddef.h>
#include <stdint.h>

#include "lua.h"

struct CloverModule {
    const char* name;
    const unsigned char* bytecode;
    size_t size;
};

struct CloverFont {
    const char* name;
    const unsigned char* data;
    size_t size;
};

// Files that ride in the firmware, found by the last part of their path: glyphs as SVG, images as PNG or JPEG.
using CloverAsset = CloverFont;

// What clover_bundle() produces: the compiled program with its fonts and assets.
struct CloverBundle {
    const CloverModule* modules;
    size_t module_count;
    const CloverFont* fonts;
    size_t font_count;
    const CloverAsset* assets;
    size_t asset_count;
};

using CloverPairFunction = void (*)(void (*job)(void* context, uint32_t part), void* context);

struct CloverConfig {
    uint32_t width;
    uint32_t height;
    float scale;
    uint32_t turns;
    const CloverModule* modules;
    size_t module_count;
    lua_Alloc allocate;
    const CloverFont* fonts;
    size_t font_count;
    int64_t (*clock)();
    bool redraw_all;
    bool (*turn)(const uint16_t* pixels, uint32_t width, uint32_t height, uint32_t x, uint32_t y, uint32_t turns);
    CloverPairFunction pair;
    uint16_t* (*acquire)();
    const CloverAsset* assets;
    size_t asset_count;
};

struct CloverDevice;

CloverDevice* clover_device_start(const CloverConfig& config);

struct CloverArea {
    int32_t x0, y0, x1, y1;
};

enum class CloverPointer { Move, Down, Up };

// Queues a finger for the next frame. x and y are pixels of the UI, time is in seconds.
void clover_device_pointer(CloverDevice* device, CloverPointer kind, float x, float y, double time);

int clover_device_frame(CloverDevice* device, double dt, uint16_t* frame, CloverArea* area = nullptr);

struct CloverTimes {
    int64_t luau;
    int64_t draw;
};
CloverTimes clover_device_times(CloverDevice* device);

int clover_device_heap(CloverDevice* device);

uint32_t clover_device_checksum(const uint16_t* frame, size_t pixels);

void clover_device_stop(CloverDevice* device);
