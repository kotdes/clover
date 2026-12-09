#include "core_check.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "clover_core.h"

static float read_float(const uint8_t* output, int slot, int field) {
    float value;
    memcpy(&value, output + slot * 32 + field * 4, sizeof value);
    return value;
}

static int check_layout(void) {
    CloverLayout* layout = clover_layout_new(1.0f);
    float style[32] = {0};
    style[23] = NAN;
    for (int field = 28; field < 32; field++) style[field] = NAN;

    int root = clover_layout_create(layout, false);
    int child = clover_layout_create(layout, false);
    int failed = 0;
    if (!clover_layout_style(layout, root, style)) failed = 1;
    style[9] = 1;
    style[10] = 40;
    if (!clover_layout_style(layout, child, style)) failed = 1;
    if (!clover_layout_insert(layout, root, child, 1)) failed = 2;
    if (!clover_layout_compute(layout, root, 800, 480, NULL, NULL)) failed = 3;

    size_t length = 0;
    const uint8_t* output = clover_layout_output(layout, &length);
    if (!failed && (read_float(output, child, 2) != 800 || read_float(output, child, 3) != 40)) failed = 4;
    clover_layout_delete(layout);
    return failed;
}

static void put_u32(uint8_t* at, uint32_t value) { memcpy(at, &value, 4); }
static void put_f32(uint8_t* at, float value) { memcpy(at, &value, 4); }

static int check_render(void) {
    uint8_t list[48 + 64] = {0};
    put_u32(list, 1);
    put_u32(list + 4, 1);
    put_f32(list + 16, 64);
    put_f32(list + 20, 32);
    put_f32(list + 24, 1);
    put_u32(list + 32, 0xFF000000);
    uint8_t* item = list + 48;
    put_f32(item + 16, 32);
    put_f32(item + 20, 32);
    put_u32(item + 24, 0xFF0000FF);
    put_u32(item + 52, 0xFFFFFFFF);

    uint16_t* frame = calloc(64 * 32, sizeof *frame);
    if (!frame) return 5;
    int failed = 0;
    if (clover_render(NULL, list, sizeof list, 1, frame, 64 * 32, NULL) != 1) failed = 6;
    else if (frame[0] != 0xF800 || frame[32 * 63] != 0) failed = 7;
    else if (clover_render(NULL, list, sizeof list, 0, frame, 16, NULL) != -1) failed = 8;
    free(frame);
    return failed;
}

int core_check(void) {
    int failed = check_layout();
    return failed ? failed : check_render();
}
