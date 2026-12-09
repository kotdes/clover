#include "panel.h"

#include <cstring>

#include "driver/ledc.h"
#include "esp_attr.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "esp_lcd_mipi_dsi.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_st7701.h"
#include "esp_ldo_regulator.h"

namespace {

#include "panel_init.inc"

constexpr gpio_num_t kBacklight = GPIO_NUM_26;
constexpr gpio_num_t kReset = GPIO_NUM_27;

esp_lcd_panel_handle_t panel;
uint16_t* buffers[2];
int front;
bool synced = true;
bool flipping;
int32_t shown[4];
volatile uint32_t refreshes;
uint32_t refreshes_at_flip;

IRAM_ATTR bool on_refresh(esp_lcd_panel_handle_t, esp_lcd_dpi_panel_event_data_t*, void*) {
    refreshes = refreshes + 1;
    return false;
}

bool backlight_start() {
    ledc_timer_config_t timer = {};
    timer.speed_mode = LEDC_LOW_SPEED_MODE;
    timer.duty_resolution = LEDC_TIMER_10_BIT;
    timer.timer_num = LEDC_TIMER_1;
    timer.freq_hz = 5000;
    timer.clk_cfg = LEDC_AUTO_CLK;

    ledc_channel_config_t channel = {};
    channel.gpio_num = kBacklight;
    channel.speed_mode = LEDC_LOW_SPEED_MODE;
    channel.channel = LEDC_CHANNEL_1;
    channel.timer_sel = LEDC_TIMER_1;
    channel.flags.output_invert = 1;

    return ledc_timer_config(&timer) == ESP_OK && ledc_channel_config(&channel) == ESP_OK;
}

}  // namespace

uint16_t* panel_start() {
    if (!backlight_start()) return nullptr;

    esp_ldo_channel_config_t power = {};
    power.chan_id = 3;
    power.voltage_mv = 2500;
    esp_ldo_channel_handle_t ldo;
    if (esp_ldo_acquire_channel(&power, &ldo) != ESP_OK) return nullptr;

    esp_lcd_dsi_bus_config_t bus_config = {};
    bus_config.num_data_lanes = 2;
    bus_config.lane_bit_rate_mbps = 500;
    esp_lcd_dsi_bus_handle_t bus;
    if (esp_lcd_new_dsi_bus(&bus_config, &bus) != ESP_OK) return nullptr;

    esp_lcd_dbi_io_config_t dbi = {};
    dbi.lcd_cmd_bits = 8;
    dbi.lcd_param_bits = 8;
    esp_lcd_panel_io_handle_t io;
    if (esp_lcd_new_panel_io_dbi(bus, &dbi, &io) != ESP_OK) return nullptr;

    esp_lcd_dpi_panel_config_t dpi = {};
    dpi.dpi_clk_src = MIPI_DSI_DPI_CLK_SRC_DEFAULT;
    dpi.dpi_clock_freq_mhz = 30;
    dpi.pixel_format = LCD_COLOR_PIXEL_FORMAT_RGB565;
    dpi.num_fbs = 2;
    dpi.video_timing.h_size = kPanelWidth;
    dpi.video_timing.v_size = kPanelHeight;
    dpi.video_timing.hsync_back_porch = 42;
    dpi.video_timing.hsync_pulse_width = 12;
    dpi.video_timing.hsync_front_porch = 42;
    dpi.video_timing.vsync_back_porch = 2;
    dpi.video_timing.vsync_pulse_width = 8;
    dpi.video_timing.vsync_front_porch = 60;

    st7701_vendor_config_t vendor = {};
    vendor.init_cmds = vendor_specific_init_default;
    vendor.init_cmds_size = sizeof(vendor_specific_init_default) / sizeof(vendor_specific_init_default[0]);
    vendor.flags.use_mipi_interface = 1;
    vendor.mipi_config.dsi_bus = bus;
    vendor.mipi_config.dpi_config = &dpi;

    esp_lcd_panel_dev_config_t device = {};
    device.bits_per_pixel = 16;
    device.rgb_ele_order = LCD_RGB_ELEMENT_ORDER_RGB;
    device.reset_gpio_num = kReset;
    device.vendor_config = &vendor;

    void* first = nullptr;
    void* second = nullptr;
    const bool started = esp_lcd_new_panel_st7701(io, &device, &panel) == ESP_OK &&
                         esp_lcd_panel_reset(panel) == ESP_OK && esp_lcd_panel_init(panel) == ESP_OK &&
                         esp_lcd_dpi_panel_get_frame_buffer(panel, 2, &first, &second) == ESP_OK;
    if (!started) return nullptr;
    esp_lcd_dpi_panel_event_callbacks_t callbacks = {};
    callbacks.on_vsync = on_refresh;
    if (esp_lcd_dpi_panel_register_event_callbacks(panel, &callbacks, nullptr) != ESP_OK) return nullptr;
    buffers[0] = static_cast<uint16_t*>(first);
    buffers[1] = static_cast<uint16_t*>(second);
    return panel_back();
}

uint16_t* panel_back() {
    if (flipping) {
        // The buffer that was on screen is free only once the screen has moved on to the new one.
        for (int waited = 0; refreshes == refreshes_at_flip && waited < 100; waited++) vTaskDelay(1);
        flipping = false;
    }
    uint16_t* back = buffers[1 - front];
    if (!synced) {
        const uint16_t* on_screen = buffers[front];
        for (int32_t y = shown[1]; y < shown[3] && shown[2] > shown[0]; y++) {
            const size_t at = static_cast<size_t>(y) * kPanelWidth + shown[0];
            memcpy(back + at, on_screen + at, (shown[2] - shown[0]) * sizeof(uint16_t));
        }
        synced = true;
    }
    return back;
}

const uint16_t* panel_front() {
    return buffers[front];
}

bool panel_show(int32_t x0, int32_t y0, int32_t x1, int32_t y1) {
    if (esp_lcd_panel_draw_bitmap(panel, 0, y0, kPanelWidth, y1, buffers[1 - front]) != ESP_OK) return false;
    front = 1 - front;
    shown[0] = x0;
    shown[1] = y0;
    shown[2] = x1;
    shown[3] = y1;
    synced = false;
    flipping = true;
    refreshes_at_flip = refreshes;
    return true;
}

void panel_light() {
    ledc_set_duty(LEDC_LOW_SPEED_MODE, LEDC_CHANNEL_1, 1023);
    ledc_update_duty(LEDC_LOW_SPEED_MODE, LEDC_CHANNEL_1);
}
