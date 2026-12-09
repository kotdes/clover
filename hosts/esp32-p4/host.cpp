#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <thread>
#include <vector>

#include "clover_device.h"

extern const CloverModule clover_modules[];
extern const size_t clover_module_count;
extern const CloverFont clover_fonts[];
extern const size_t clover_font_count;
extern const CloverAsset clover_assets[];
extern const size_t clover_asset_count;

static void* allocate(void*, void* pointer, size_t, size_t size) {
    if (size == 0) {
        free(pointer);
        return nullptr;
    }
    return realloc(pointer, size);
}

static uint16_t* turn_into;
static uint32_t turn_stride;
static uint32_t turned_strips;

static bool turn(const uint16_t* pixels, uint32_t width, uint32_t height, uint32_t x, uint32_t y, uint32_t turns) {
    if (turns != 1) return false;
    for (uint32_t row = 0; row < height; row++) {
        for (uint32_t column = 0; column < width; column++) {
            turn_into[static_cast<size_t>(y + column) * turn_stride + x + height - 1 - row] = *pixels++;
        }
    }
    turned_strips++;
    return true;
}

static void pair(void (*job)(void* context, uint32_t part), void* context) {
    std::thread other(job, context, 1u);
    job(context, 0);
    other.join();
}

int main(int argc, char** argv) {
    unsigned width = 800, height = 480;
    float scale = 1.5f;
    const char* screen = getenv("CLOVER_SCREEN");
    if (screen && sscanf(screen, "%u %u %f", &width, &height, &scale) != 3) return 1;
    CloverDevice* device = clover_device_start({width, height, scale, 0, clover_modules, clover_module_count, allocate,
                                                  clover_fonts, clover_font_count, nullptr, false, nullptr, pair, nullptr, clover_assets, clover_asset_count});
    if (!device) return 1;
    std::vector<uint16_t> frame(width * height);
    const int steps = argc > 2 ? atoi(argv[2]) : 120;
    int drawn = 0;
    double spent = 0;
    for (int step = 0; step < steps; step++) {
        const auto started = std::chrono::steady_clock::now();
        const int result = clover_device_frame(device, 1.0 / 60, frame.data());
        if (result < 0) return 1;
        if (result == 1) {
            drawn++;
            spent += std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - started).count();
        }
    }
    printf("%d of %d frames drew, %.2f ms each, Luau heap %d KB\n", drawn, steps, drawn ? spent / drawn : 0,
           clover_device_heap(device));
    std::vector<uint16_t> turned(width * height), full(width * height);
    CloverDevice* panel = clover_device_start({width, height, scale, 1, clover_modules, clover_module_count, allocate,
                                               clover_fonts, clover_font_count, nullptr, false, turn, nullptr, nullptr, clover_assets, clover_asset_count});
    CloverDevice* whole = clover_device_start({width, height, scale, 1, clover_modules, clover_module_count, allocate,
                                               clover_fonts, clover_font_count, nullptr, true, nullptr, pair, nullptr, clover_assets, clover_asset_count});
    if (!panel || !whole) return 1;
    turn_into = turned.data();
    turn_stride = height;
    long changed = 0;
    // CLOVER_TAP="x y" touches that pixel of the UI at step 30 and lifts at step 31.
    float tap_x = 0, tap_y = 0;
    const char* tap_text = getenv("CLOVER_TAP");
    const bool tap = tap_text && sscanf(tap_text, "%f %f", &tap_x, &tap_y) == 2;
    for (int step = 0; step < steps; step++) {
        CloverArea area;
        if (tap && (step == 30 || step == 31)) {
            for (CloverDevice* device : {panel, whole})
                clover_device_pointer(device, step == 30 ? CloverPointer::Down : CloverPointer::Up, tap_x, tap_y, step);
        }
        const int result = clover_device_frame(panel, 1.0 / 60, turned.data(), &area);
        if (result < 0 || clover_device_frame(whole, 1.0 / 60, full.data()) < 0) return 1;
        if (result == 1 && step > 0) changed += static_cast<long>(area.x1 - area.x0) * (area.y1 - area.y0);
        if (turned != full) {
            printf("step %d: drawing only what changed differs from drawing everything\n", step);
            return 1;
        }
    }
    printf("every step equals a full redraw, %ld pixels redrawn after the first\n", changed);
    if (turned_strips == 0) return 1;
    printf("frame checksum: %08x\n", static_cast<unsigned>(clover_device_checksum(turned.data(), turned.size())));
    clover_device_stop(panel);
    clover_device_stop(whole);

    if (argc > 1) {
        FILE* file = fopen(argv[1], "wb");
        if (!file) return 1;
        fprintf(file, "P6\n%u %u\n255\n", width, height);
        for (uint16_t pixel : frame) {
            const unsigned r = pixel >> 11, g = (pixel >> 5) & 63, b = pixel & 31;
            const unsigned char rgb[3] = {static_cast<unsigned char>((r << 3) | (r >> 2)),
                                          static_cast<unsigned char>((g << 2) | (g >> 4)),
                                          static_cast<unsigned char>((b << 3) | (b >> 2))};
            fwrite(rgb, 1, 3, file);
        }
        fclose(file);
    }
    clover_device_stop(device);
}
