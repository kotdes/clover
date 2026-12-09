#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct CloverLayout CloverLayout;

typedef void (*CloverMeasure)(void* context, uint32_t slot, float width, uint32_t width_mode, float height,
                              uint32_t height_mode, float* out_width, float* out_height);

CloverLayout* clover_layout_new(float scale);
void clover_layout_delete(CloverLayout* layout);
int32_t clover_layout_create(CloverLayout* layout, bool text);
bool clover_layout_style(CloverLayout* layout, uint32_t slot, const float style[32]);
bool clover_layout_insert(CloverLayout* layout, uint32_t parent, uint32_t child, uint32_t index);
bool clover_layout_margins(CloverLayout* layout, uint32_t slot, const float margin[4]);
bool clover_layout_margin(CloverLayout* layout, uint32_t slot, uint32_t edge, float value);
bool clover_layout_dirty(CloverLayout* layout, uint32_t slot);
bool clover_layout_detach(CloverLayout* layout, uint32_t parent, uint32_t child);
void clover_layout_remove(CloverLayout* layout, uint32_t slot);

typedef struct {
    uint32_t kind;
    float value;
} CloverTrack;

bool clover_layout_grid(CloverLayout* layout, uint32_t slot, const CloverTrack* columns, size_t column_count,
                        const CloverTrack* rows, size_t row_count, const CloverTrack* auto_rows, size_t auto_row_count,
                        float column_gap, float row_gap);
bool clover_layout_flex(CloverLayout* layout, uint32_t slot);
bool clover_layout_place(CloverLayout* layout, uint32_t slot, int16_t column, int16_t columns, int16_t row,
                         int16_t rows);
bool clover_layout_compute(CloverLayout* layout, uint32_t root, float width, float height, CloverMeasure measure,
                           void* context);
const uint8_t* clover_layout_output(const CloverLayout* layout, size_t* length);

typedef struct CloverText CloverText;

typedef struct {
    const uint8_t* glyphs;
    size_t count;
    const uint32_t* breaks;
    size_t break_count;
    const uint32_t* hard;
    size_t hard_count;
    float ascent, descent, line_gap, width;
    uint32_t base_level;
    void* owner;
} CloverShaped;

CloverText* clover_text_new(void);
void clover_text_delete(CloverText* text);
typedef bool (*CloverTurn)(const uint16_t* pixels, uint32_t width, uint32_t height, uint32_t x, uint32_t y,
                           uint32_t turns);
void clover_text_set_turn(CloverText* text, CloverTurn turn);
typedef void (*CloverPair)(void (*job)(void* context, uint32_t part), void* context);

void clover_text_set_pair(CloverText* text, CloverPair pair);
void clover_text_forget(CloverText* text);
int32_t clover_text_load(CloverText* text, const uint8_t* data, size_t length);
// An SVG drawn as a mask in the text colour. Returns the number to draw it with, or 0xFFFFFFFF.
uint32_t clover_glyph_add(CloverText* text, const uint8_t* svg, size_t length);
// A PNG or JPEG. Returns the number to draw it with, or -1, and its size.
int32_t clover_image_add(CloverText* text, const uint8_t* data, size_t length, uint32_t* width, uint32_t* height);
void clover_image_remove(CloverText* text, uint32_t id);
bool clover_text_shape(const CloverText* text, uint32_t font, float size, const char* string, size_t length,
                       const uint32_t* fallbacks, size_t fallback_count, uint32_t direction, const char* language,
                       size_t language_length, CloverShaped* out);
void clover_shaped_free(CloverShaped* shaped);

int32_t clover_render(CloverText* text, const uint8_t* list, size_t length, uint32_t turns, uint16_t* frame,
                      size_t pixels, int32_t* drawn);

#ifdef __cplusplus
}
#endif
