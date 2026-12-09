#include "sim_lcd.h"

#include "driver/gpio.h"
#include "driver/spi_master.h"
#include "esp_heap_caps.h"
#include "esp_lcd_panel_io.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"

namespace {

constexpr gpio_num_t kMosi = GPIO_NUM_20;
constexpr gpio_num_t kClock = GPIO_NUM_21;
constexpr gpio_num_t kSelect = GPIO_NUM_23;
constexpr gpio_num_t kDataCommand = GPIO_NUM_26;
constexpr gpio_num_t kReset = GPIO_NUM_27;

constexpr uint32_t kStrip = 32;
constexpr size_t kStripBytes = kSimLcdWidth * kStrip * 2;

esp_lcd_panel_io_handle_t io;
SemaphoreHandle_t sent;
uint16_t* strip;

bool on_sent(esp_lcd_panel_io_handle_t, esp_lcd_panel_io_event_data_t*, void*) {
    BaseType_t woken = pdFALSE;
    xSemaphoreGiveFromISR(sent, &woken);
    return woken == pdTRUE;
}

bool command(uint8_t code, const uint8_t* data = nullptr, size_t length = 0) {
    return esp_lcd_panel_io_tx_param(io, code, data, length) == ESP_OK;
}

bool window(uint8_t code, uint32_t first, uint32_t last) {
    const uint8_t data[4] = {static_cast<uint8_t>(first >> 8), static_cast<uint8_t>(first),
                             static_cast<uint8_t>(last >> 8), static_cast<uint8_t>(last)};
    return command(code, data, sizeof data);
}

}  // namespace

bool sim_lcd_start() {
    sent = xSemaphoreCreateBinary();
    strip = static_cast<uint16_t*>(heap_caps_malloc(kStripBytes, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL));
    if (!sent || !strip) return false;

    spi_bus_config_t bus = {};
    bus.mosi_io_num = kMosi;
    bus.miso_io_num = -1;
    bus.sclk_io_num = kClock;
    bus.quadwp_io_num = -1;
    bus.quadhd_io_num = -1;
    bus.max_transfer_sz = kStripBytes;
    if (spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_CH_AUTO) != ESP_OK) return false;

    esp_lcd_panel_io_spi_config_t config = {};
    config.cs_gpio_num = kSelect;
    config.dc_gpio_num = kDataCommand;
    config.pclk_hz = 40 * 1000 * 1000;
    config.trans_queue_depth = 1;
    config.on_color_trans_done = on_sent;
    config.lcd_cmd_bits = 8;
    config.lcd_param_bits = 8;
    if (esp_lcd_new_panel_io_spi(SPI2_HOST, &config, &io) != ESP_OK) return false;

    gpio_reset_pin(kReset);
    gpio_set_direction(kReset, GPIO_MODE_OUTPUT);
    gpio_set_level(kReset, 0);
    vTaskDelay(pdMS_TO_TICKS(10));
    gpio_set_level(kReset, 1);
    vTaskDelay(pdMS_TO_TICKS(120));

    const uint8_t pixels16 = 0x55;
    const uint8_t orientation = 0x48;
    bool ok = command(0x11);
    vTaskDelay(pdMS_TO_TICKS(120));
    ok = ok && command(0x3A, &pixels16, 1) && command(0x36, &orientation, 1);
    return ok && command(0x29);
}

bool sim_lcd_show(const uint16_t* frame, uint32_t x0, uint32_t y0, uint32_t x1, uint32_t y1) {
    const uint32_t width = x1 - x0;
    for (uint32_t top = y0; top < y1; top += kStrip) {
        const uint32_t rows = y1 - top < kStrip ? y1 - top : kStrip;
        uint16_t* into = strip;
        for (uint32_t row = top; row < top + rows; row++) {
            const uint16_t* from = frame + static_cast<size_t>(row) * kSimLcdWidth + x0;
            for (uint32_t column = 0; column < width; column++) *into++ = __builtin_bswap16(from[column]);
        }
        if (!window(0x2A, x0, x1 - 1) || !window(0x2B, top, top + rows - 1)) return false;
        if (esp_lcd_panel_io_tx_color(io, 0x2C, strip, static_cast<size_t>(width) * rows * 2) != ESP_OK) return false;
        if (xSemaphoreTake(sent, pdMS_TO_TICKS(1000)) != pdTRUE) return false;
    }
    return true;
}
