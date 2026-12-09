#include "touch.h"

#include <cstdio>

#include "driver/i2c_master.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_touch_gt911.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "panel.h"

namespace {

constexpr gpio_num_t kClock = GPIO_NUM_8;
constexpr gpio_num_t kData = GPIO_NUM_7;

struct Event {
    CloverPointer kind;
    float x;
    float y;
    double time;
};

constexpr uint32_t kQueue = 16;

esp_lcd_touch_handle_t touch;
bool down;
float last_x;
float last_y;
uint32_t ui_height;
uint32_t ui_width;
portMUX_TYPE lock = portMUX_INITIALIZER_UNLOCKED;
Event queue[kQueue];
uint32_t queued;

void push(CloverPointer kind, float x, float y, double time) {
    portENTER_CRITICAL(&lock);
    if (queued < kQueue) queue[queued++] = {kind, x, y, time};
    portEXIT_CRITICAL(&lock);
}

void read_finger() {
    if (esp_lcd_touch_read_data(touch) != ESP_OK) return;
    uint16_t x[1];
    uint16_t y[1];
    uint8_t count = 0;
    const bool pressed = esp_lcd_touch_get_coordinates(touch, x, y, nullptr, &count, 1) && count > 0;
    const double now = esp_timer_get_time() / 1e6;
    if (pressed) {
        // The UI is a quarter turn from the panel: its top left is at the panel's top right.
        last_x = static_cast<float>(y[0]);
        last_y = static_cast<float>(ui_height) - 1.0f - static_cast<float>(x[0]);
        if (last_x > ui_width - 1.0f) last_x = ui_width - 1.0f;
        if (last_y < 0.0f) last_y = 0.0f;
        if (!down) printf("touch at panel %u, %u\n", x[0], y[0]);
        push(down ? CloverPointer::Move : CloverPointer::Down, last_x, last_y, now);
    } else if (down) {
        push(CloverPointer::Up, last_x, last_y, now);
    }
    down = pressed;
}

void watch(void*) {
    TickType_t wake = xTaskGetTickCount();
    for (;;) {
        vTaskDelayUntil(&wake, pdMS_TO_TICKS(8));
        read_finger();
    }
}

}  // namespace

bool touch_start() {
    i2c_master_bus_config_t bus_config = {};
    bus_config.clk_source = I2C_CLK_SRC_DEFAULT;
    bus_config.i2c_port = I2C_NUM_0;
    bus_config.sda_io_num = kData;
    bus_config.scl_io_num = kClock;
    bus_config.flags.enable_internal_pullup = true;
    i2c_master_bus_handle_t bus;
    if (i2c_new_master_bus(&bus_config, &bus) != ESP_OK) return false;

    esp_lcd_panel_io_i2c_config_t io_config = {};
    io_config.dev_addr = ESP_LCD_TOUCH_IO_I2C_GT911_ADDRESS;
    io_config.scl_speed_hz = 400000;
    io_config.control_phase_bytes = 1;
    io_config.lcd_cmd_bits = 16;
    io_config.flags.disable_control_phase = 1;
    if (i2c_master_probe(bus, io_config.dev_addr, 50) != ESP_OK) {
        io_config.dev_addr = ESP_LCD_TOUCH_IO_I2C_GT911_ADDRESS_BACKUP;
    }
    esp_lcd_panel_io_handle_t io;
    if (esp_lcd_new_panel_io_i2c(bus, &io_config, &io) != ESP_OK) return false;

    esp_lcd_touch_config_t config = {};
    config.x_max = kPanelWidth;
    config.y_max = kPanelHeight;
    config.rst_gpio_num = GPIO_NUM_NC;
    config.int_gpio_num = GPIO_NUM_NC;
    return esp_lcd_touch_new_i2c_gt911(io, &config, &touch) == ESP_OK;
}

void touch_poll(CloverDevice* device, uint32_t width, uint32_t height) {
    if (!touch) return;
    if (!ui_width) {
        ui_width = width;
        ui_height = height;
        xTaskCreatePinnedToCore(watch, "touch", 4096, nullptr, 2, nullptr, 1);
    }
    Event events[kQueue];
    uint32_t count;
    portENTER_CRITICAL(&lock);
    count = queued;
    for (uint32_t index = 0; index < count; index++) events[index] = queue[index];
    queued = 0;
    portEXIT_CRITICAL(&lock);
    for (uint32_t index = 0; index < count; index++) {
        clover_device_pointer(device, events[index].kind, events[index].x, events[index].y, events[index].time);
    }
}
