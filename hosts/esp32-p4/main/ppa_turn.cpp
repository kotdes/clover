#include "ppa_turn.h"

#include "driver/ppa.h"

namespace {

ppa_client_handle_t client;
uint16_t* frame;
uint32_t frame_width;
uint32_t frame_height;
uint32_t count;

}  // namespace

bool ppa_turn_start(uint16_t* into, uint32_t width, uint32_t height) {
    frame = into;
    frame_width = width;
    frame_height = height;
    ppa_client_config_t config = {};
    config.oper_type = PPA_OPERATION_SRM;
    return ppa_register_client(&config, &client) == ESP_OK;
}

bool ppa_turn(const uint16_t* pixels, uint32_t width, uint32_t height, uint32_t x, uint32_t y, uint32_t turns) {
    ppa_srm_oper_config_t operation = {};
    operation.in.buffer = pixels;
    operation.in.pic_w = operation.in.block_w = width;
    operation.in.pic_h = operation.in.block_h = height;
    operation.in.srm_cm = PPA_SRM_COLOR_MODE_RGB565;
    operation.out.buffer = frame;
    operation.out.buffer_size = frame_width * frame_height * sizeof(uint16_t);
    operation.out.pic_w = frame_width;
    operation.out.pic_h = frame_height;
    operation.out.block_offset_x = x;
    operation.out.block_offset_y = y;
    operation.out.srm_cm = PPA_SRM_COLOR_MODE_RGB565;
    operation.rotation_angle = turns == 1   ? PPA_SRM_ROTATION_ANGLE_270
                               : turns == 2 ? PPA_SRM_ROTATION_ANGLE_180
                                            : PPA_SRM_ROTATION_ANGLE_90;
    operation.scale_x = 1;
    operation.scale_y = 1;
    operation.mode = PPA_TRANS_MODE_BLOCKING;
    if (ppa_do_scale_rotate_mirror(client, &operation) != ESP_OK) return false;
    count++;
    return true;
}

uint32_t ppa_turn_count() {
    return count;
}
