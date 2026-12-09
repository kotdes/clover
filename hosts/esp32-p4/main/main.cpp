#include <cstdio>

#include "clover_device.h"
#include "core_check.h"
#include "esp_heap_caps.h"
#include "esp_timer.h"
#include "second_core.h"
#ifdef CLOVER_PPA
#include "ppa_turn.h"
#endif
#ifdef CLOVER_SIM_LCD35
#include "sim_lcd.h"
#else
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "panel.h"
#include "touch.h"
#endif

extern const CloverModule clover_modules[];
extern const size_t clover_module_count;
extern const CloverFont clover_fonts[];
extern const size_t clover_font_count;
extern const CloverAsset clover_assets[];
extern const size_t clover_asset_count;

namespace {

#ifdef CLOVER_SIM_LCD35
constexpr uint32_t kWidth = 480;
constexpr uint32_t kHeight = 320;
constexpr float kScale = 1.0f;
static_assert(kWidth == kSimLcdHeight && kHeight == kSimLcdWidth, "the UI is a quarter turn from the panel");
#else
constexpr uint32_t kWidth = 800;
constexpr uint32_t kHeight = 480;
constexpr float kScale = 1.5f;
#endif
constexpr uint32_t kTurns = 1;
#ifndef CLOVER_SIM_LCD35
static_assert(kWidth == kPanelHeight && kHeight == kPanelWidth, "the UI is a quarter turn from the panel");
#endif

void* allocate(void*, void* pointer, size_t, size_t size) {
    if (size == 0) {
        heap_caps_free(pointer);
        return nullptr;
    }
    return heap_caps_realloc(pointer, size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
}

void report(const char* stage) {
    printf("%s: %u bytes of PSRAM free, %u internal\n", stage,
           static_cast<unsigned>(heap_caps_get_free_size(MALLOC_CAP_SPIRAM)),
           static_cast<unsigned>(heap_caps_get_free_size(MALLOC_CAP_INTERNAL)));
}

}  // namespace

extern "C" void app_main() {
    report("start");
    const int failed = core_check();
    printf("clover-core: %s %d\n", failed ? "failed at step" : "ok", failed);

#ifdef CLOVER_SIM_LCD35
    uint16_t* frame = static_cast<uint16_t*>(heap_caps_aligned_calloc(64, kWidth * kHeight, 2, MALLOC_CAP_SPIRAM));
#else
    uint16_t* frame = panel_start();
#endif
    if (!frame) {
        printf("no memory for the frame buffer\n");
        return;
    }
#ifdef CLOVER_PPA
    const auto turn = ppa_turn_start(frame, kHeight, kWidth) ? ppa_turn : nullptr;
#else
    constexpr auto turn = nullptr;
#endif
    const auto pair = second_core_start() ? second_core_pair : nullptr;
    CloverDevice* device = clover_device_start(
        {kWidth, kHeight, kScale, kTurns, clover_modules, clover_module_count, allocate, clover_fonts, clover_font_count, esp_timer_get_time, false,
         turn, pair,
#ifdef CLOVER_SIM_LCD35
         nullptr
#else
         panel_back
#endif
         , clover_assets, clover_asset_count});
    if (!device) return;
    report("app loaded");

#ifdef CLOVER_SIM_LCD35
    if (!sim_lcd_start()) {
        printf("the simulator's screen did not start\n");
        return;
    }
#endif

#ifndef CLOVER_SIM_LCD35
    if (!touch_start()) printf("the touch screen did not start\n");
#endif
    for (int step = 0; step < 120; step++) {
#ifndef CLOVER_SIM_LCD35
        touch_poll(device, kWidth, kHeight);
        vTaskDelay(1);
#endif
        const int64_t started = esp_timer_get_time();
        CloverArea area;
#ifndef CLOVER_SIM_LCD35
        frame = panel_back();
#endif
        const int result = clover_device_frame(device, 1.0 / 60, frame, &area);
        if (result < 0) break;
        if (result == 1) {
            const CloverTimes times = clover_device_times(device);
            const int64_t drawn = esp_timer_get_time();
#ifdef CLOVER_SIM_LCD35
            if (!sim_lcd_show(frame, area.x0, area.y0, area.x1, area.y1)) {
                printf("the frame did not reach the screen\n");
                break;
            }
#else
            if (!panel_show(area.x0, area.y0, area.x1, area.y1)) {
                printf("the frame did not reach the screen\n");
                break;
            }
            panel_light();
#endif
            printf("frame %d: %ld pixels, %lld us (luau %lld, draw %lld, send %lld)\n", step,
                   static_cast<long>((area.x1 - area.x0) * (area.y1 - area.y0)),
                   static_cast<long long>(esp_timer_get_time() - started), static_cast<long long>(times.luau),
                   static_cast<long long>(times.draw), static_cast<long long>(esp_timer_get_time() - drawn));
        }
    }
#ifdef CLOVER_PPA
    printf("strips turned by the PPA: %u\n", static_cast<unsigned>(ppa_turn_count()));
#endif
#ifdef CLOVER_SIM_LCD35
    const uint16_t* shown = frame;
#else
    const uint16_t* shown = panel_front();
#endif
    printf("frame checksum: %08x\n", static_cast<unsigned>(clover_device_checksum(shown, kWidth * kHeight)));
    printf("Luau heap: %d KB\n", clover_device_heap(device));
    report("after");
#ifdef CLOVER_SIM_LCD35
    clover_device_stop(device);
    heap_caps_free(frame);
#else
    int64_t last = esp_timer_get_time();
    int64_t report_at = last + 2000000;
    int frames = 0;
    int64_t luau = 0, draw = 0, worst = 0, pixels = 0;
    TickType_t wake = xTaskGetTickCount();
    for (;;) {
        vTaskDelayUntil(&wake, pdMS_TO_TICKS(16));
        touch_poll(device, kWidth, kHeight);
        const int64_t now = esp_timer_get_time();
        CloverArea area;
        const int result = clover_device_frame(device, (now - last) / 1e6, nullptr, &area);
        last = now;
        if (result < 0 || (result == 1 && !panel_show(area.x0, area.y0, area.x1, area.y1))) break;
        if (result == 1) {
            const CloverTimes times = clover_device_times(device);
            const int64_t total = esp_timer_get_time() - now;
            frames++;
            luau += times.luau;
            draw += times.draw;
            pixels += static_cast<int64_t>(area.x1 - area.x0) * (area.y1 - area.y0);
            if (total > worst) worst = total;
        }
        if (now >= report_at) {
            if (frames) {
                printf("live: %d frames in 2 s, mean luau %lld us, draw %lld us, %lld pixels, worst %lld us\n", frames,
                       static_cast<long long>(luau / frames), static_cast<long long>(draw / frames),
                       static_cast<long long>(pixels / frames), static_cast<long long>(worst));
            }
            frames = 0;
            luau = draw = worst = pixels = 0;
            report_at = now + 2000000;
        }
    }
#endif
}
