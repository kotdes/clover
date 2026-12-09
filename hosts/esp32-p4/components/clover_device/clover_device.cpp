#include "clover_device.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iterator>
#include <string>

#include "Luau/Common.h"
#include "clover_core.h"
#include "lualib.h"

struct PointerEvent {
    CloverPointer kind;
    float x;
    float y;
    double time;
};

struct CloverDevice {
    PointerEvent pointers[16];
    uint32_t pointer_count;
    uint32_t buttons;
    lua_State* state;
    CloverConfig config;
    int frame_function;
    CloverText* text;
    int32_t* font_ids;
    CloverTimes times;
};

namespace {

const char* const kLayout = "CloverLayout";
const char* const kModules = "CloverModules";

struct LayoutHandle {
    CloverLayout* layout;
    int buffer;
    size_t length;
};

CloverDevice* device_of(lua_State* L) {
    return static_cast<CloverDevice*>(lua_callbacks(L)->userdata);
}

std::string resolve(const std::string& from, const std::string& wanted) {
    if (wanted.rfind("@clover/", 0) == 0) return wanted.substr(8);
    if (wanted.rfind("@pantheon", 0) == 0) return "pantheon" + wanted.substr(9);
    std::string path = from.substr(0, from.find_last_of('/') == std::string::npos ? 0 : from.find_last_of('/'));
    size_t start = 0;
    while (start <= wanted.size()) {
        size_t end = wanted.find('/', start);
        if (end == std::string::npos) end = wanted.size();
        const std::string part = wanted.substr(start, end - start);
        if (part == "..") {
            const size_t slash = path.find_last_of('/');
            path.erase(slash == std::string::npos ? 0 : slash);
        } else if (part != "." && !part.empty()) {
            if (!path.empty()) path += '/';
            path += part;
        }
        start = end + 1;
    }
    return path;
}

void load_module(lua_State* L, const char* name) {
    lua_getfield(L, LUA_REGISTRYINDEX, kModules);
    lua_getfield(L, -1, name);
    if (!lua_isnil(L, -1)) {
        lua_remove(L, -2);
        return;
    }
    lua_pop(L, 1);
    const CloverConfig& config = device_of(L)->config;
    const std::string folder = std::string(name) + "/init";
    for (size_t index = 0; index < config.module_count; index++) {
        const CloverModule& module = config.modules[index];
        if (strcmp(module.name, name) != 0 && strcmp(module.name, folder.c_str()) != 0) continue;
        const std::string chunk = std::string("=") + name;
        if (luau_load(L, chunk.c_str(), reinterpret_cast<const char*>(module.bytecode), module.size, 0) != 0) {
            lua_error(L);
        }
        lua_call(L, 0, 1);
        lua_pushvalue(L, -1);
        lua_setfield(L, -3, name);
        lua_remove(L, -2);
        return;
    }
    luaL_error(L, "there is no module \"%s\" in the firmware", name);
}

int require_module(lua_State* L) {
    const char* wanted = luaL_checkstring(L, 1);
    lua_Debug caller;
    if (!lua_getinfo(L, 1, "s", &caller) || !caller.source) luaL_error(L, "require has no caller");
    const char* from = caller.source[0] == '=' ? caller.source + 1 : caller.source;
    char name[128];
    snprintf(name, sizeof name, "%s", resolve(from, wanted).c_str());
    load_module(L, name);
    return 1;
}

int warn(lua_State* L) {
    for (int index = 1; index <= lua_gettop(L); index++) {
        printf("%s%s", index == 1 ? "warning: " : " ", luaL_tolstring(L, index, nullptr));
        lua_pop(L, 1);
    }
    printf("\n");
    return 0;
}

CloverLayout* layout_of(lua_State* L) {
    return static_cast<LayoutHandle*>(luaL_checkudata(L, 1, kLayout))->layout;
}

uint32_t slot_of(lua_State* L, int index) {
    return static_cast<uint32_t>(luaL_checkinteger(L, index));
}

float number_of(lua_State* L, int index) {
    return static_cast<float>(luaL_checknumber(L, index));
}

void ensure(lua_State* L, bool ok) {
    if (!ok) luaL_error(L, "the layout rejected a call, probably for a node that does not exist");
}

int layout_create(lua_State* L) {
    const int32_t slot = clover_layout_create(layout_of(L), lua_toboolean(L, 2));
    ensure(L, slot >= 0);
    lua_pushinteger(L, slot);
    return 1;
}

int layout_style(lua_State* L) {
    CloverLayout* layout = layout_of(L);
    size_t length = 0;
    const void* data = luaL_checkbuffer(L, 3, &length);
    float style[32];
    if (length < sizeof style) luaL_error(L, "the style buffer is too short");
    memcpy(style, data, sizeof style);
    ensure(L, clover_layout_style(layout, slot_of(L, 2), style));
    return 0;
}

int layout_margins(lua_State* L) {
    const float margin[4] = {number_of(L, 3), number_of(L, 4), number_of(L, 5), number_of(L, 6)};
    ensure(L, clover_layout_margins(layout_of(L), slot_of(L, 2), margin));
    return 0;
}

int layout_margin(lua_State* L) {
    ensure(L, clover_layout_margin(layout_of(L), slot_of(L, 2), slot_of(L, 3), number_of(L, 4)));
    return 0;
}

int layout_dirty(lua_State* L) {
    ensure(L, clover_layout_dirty(layout_of(L), slot_of(L, 2)));
    return 0;
}

int layout_insert(lua_State* L) {
    ensure(L, clover_layout_insert(layout_of(L), slot_of(L, 2), slot_of(L, 3), slot_of(L, 4)));
    return 0;
}

int layout_detach(lua_State* L) {
    ensure(L, clover_layout_detach(layout_of(L), slot_of(L, 2), slot_of(L, 3)));
    return 0;
}

int layout_free(lua_State* L) {
    clover_layout_remove(layout_of(L), slot_of(L, 2));
    return 0;
}

int layout_flex(lua_State* L) {
    ensure(L, clover_layout_flex(layout_of(L), slot_of(L, 2)));
    return 0;
}

int layout_place(lua_State* L) {
    ensure(L, clover_layout_place(layout_of(L), slot_of(L, 2), luaL_checkinteger(L, 3), luaL_checkinteger(L, 4),
                                  luaL_checkinteger(L, 5), luaL_checkinteger(L, 6)));
    return 0;
}

constexpr int kMaxTracks = 64;

CloverTrack read_track(lua_State* L) {
    if (lua_type(L, -1) == LUA_TNUMBER) return {1, static_cast<float>(lua_tonumber(L, -1))};
    const char* text = lua_type(L, -1) == LUA_TSTRING ? lua_tostring(L, -1) : "";
    if (strcmp(text, "auto") == 0) return {0, 0};
    char* end = nullptr;
    const float value = strtof(text, &end);
    if (end != text && strcmp(end, "fr") == 0) return {3, value};
    if (end != text && strcmp(end, "%") == 0) return {2, value / 100};
    luaL_error(L, "a grid track is a number of pixels, \"auto\", \"1fr\" or \"50%%\"");
}

size_t read_tracks(lua_State* L, int index, CloverTrack* into) {
    if (lua_isnoneornil(L, index)) return 0;
    if (lua_type(L, index) == LUA_TNUMBER) {
        int count = lua_tointeger(L, index);
        count = count < 0 ? 0 : count > kMaxTracks ? kMaxTracks : count;
        for (int track = 0; track < count; track++) into[track] = {3, 1};
        return count;
    }
    if (!lua_istable(L, index)) {
        lua_pushvalue(L, index);
        into[0] = read_track(L);
        lua_pop(L, 1);
        return 1;
    }
    const int count = lua_objlen(L, index);
    if (count > kMaxTracks) luaL_error(L, "a grid has at most %d tracks here", kMaxTracks);
    for (int track = 0; track < count; track++) {
        lua_rawgeti(L, index, track + 1);
        into[track] = read_track(L);
        lua_pop(L, 1);
    }
    return count;
}

int layout_grid(lua_State* L) {
    CloverLayout* layout = layout_of(L);
    CloverTrack columns[kMaxTracks], rows[kMaxTracks], auto_rows[kMaxTracks];
    const size_t column_count = read_tracks(L, 3, columns);
    const size_t row_count = read_tracks(L, 4, rows);
    const size_t auto_row_count = read_tracks(L, 5, auto_rows);
    ensure(L, clover_layout_grid(layout, slot_of(L, 2), columns, column_count, rows, row_count, auto_rows,
                                 auto_row_count, number_of(L, 6), number_of(L, 7)));
    return 0;
}

struct Measuring {
    lua_State* state;
    int function;
    bool failed;
};

void measure_text(void* context, uint32_t slot, float width, uint32_t width_mode, float height, uint32_t height_mode,
                  float* out_width, float* out_height) {
    Measuring* measuring = static_cast<Measuring*>(context);
    if (measuring->failed) return;
    lua_State* L = measuring->state;
    lua_pushvalue(L, measuring->function);
    lua_pushinteger(L, slot);
    lua_pushnumber(L, width);
    lua_pushinteger(L, width_mode);
    lua_pushnumber(L, height);
    lua_pushinteger(L, height_mode);
    if (lua_pcall(L, 5, 2, 0) != 0) {
        measuring->failed = true;
        return;
    }
    *out_width = static_cast<float>(lua_tonumber(L, -2));
    *out_height = static_cast<float>(lua_tonumber(L, -1));
    lua_pop(L, 2);
}

int layout_compute(lua_State* L) {
    CloverLayout* layout = layout_of(L);
    const uint32_t root = slot_of(L, 2);
    const float width = number_of(L, 3), height = number_of(L, 4);
    luaL_checktype(L, 5, LUA_TFUNCTION);
    Measuring measuring = {L, 5, false};
    const bool ok = clover_layout_compute(layout, root, width, height, measure_text, &measuring);
    if (measuring.failed) lua_error(L);
    ensure(L, ok);
    size_t length = 0;
    const uint8_t* output = clover_layout_output(layout, &length);
    LayoutHandle* handle = static_cast<LayoutHandle*>(lua_touserdata(L, 1));
    if (handle->length == length) {
        lua_getref(L, handle->buffer);
        memcpy(lua_tobuffer(L, -1, nullptr), output, length);
        return 1;
    }
    memcpy(lua_newbuffer(L, length), output, length);
    if (handle->length) lua_unref(L, handle->buffer);
    handle->buffer = lua_ref(L, -1);
    handle->length = length;
    return 1;
}

int new_layout(lua_State* L) {
    const float scale = number_of(L, 1);
    LayoutHandle* handle = static_cast<LayoutHandle*>(lua_newuserdatadtor(L, sizeof(LayoutHandle), [](lua_State*, void* data) {
        clover_layout_delete(static_cast<LayoutHandle*>(data)->layout);
    }));
    *handle = {clover_layout_new(scale), 0, 0};
    luaL_getmetatable(L, kLayout);
    lua_setmetatable(L, -2);
    return 1;
}

int load_font(lua_State* L) {
    if (lua_istable(L, 1)) {
        lua_getfield(L, 1, "Path");
        if (!lua_isstring(L, -1)) luaL_error(L, "the device has no system fonts: load a font file by its path");
        lua_replace(L, 1);
    }
    const char* path = luaL_checkstring(L, 1);
    const char* slash = strrchr(path, '/');
    const char* name = slash ? slash + 1 : path;
    CloverDevice* device = device_of(L);
    for (size_t index = 0; index < device->config.font_count; index++) {
        const CloverFont& font = device->config.fonts[index];
        if (strcmp(font.name, name) != 0) continue;
        if (device->font_ids[index] < 0) {
            device->font_ids[index] = clover_text_load(device->text, font.data, font.size);
            if (device->font_ids[index] < 0) luaL_error(L, "%s is not a usable font", name);
        }
        lua_pushinteger(L, device->font_ids[index]);
        return 1;
    }
    luaL_error(L, "there is no font \"%s\" in the firmware", name);
}

const CloverAsset* find_asset(CloverDevice* device, const char* path) {
    const char* slash = strrchr(path, '/');
    const char* name = slash ? slash + 1 : path;
    for (size_t index = 0; index < device->config.asset_count; index++) {
        if (strcmp(device->config.assets[index].name, name) == 0) return &device->config.assets[index];
    }
    return nullptr;
}

int add_glyph(lua_State* L, const uint8_t* svg, size_t length, const char* what) {
    const uint32_t id = clover_glyph_add(device_of(L)->text, svg, length);
    if (id == 0xFFFFFFFFu) luaL_error(L, "%s is not a usable SVG", what);
    lua_pushinteger(L, static_cast<int>(id));
    return 1;
}

int load_glyph(lua_State* L) {
    const char* path = luaL_checkstring(L, 1);
    const CloverAsset* asset = find_asset(device_of(L), path);
    if (!asset) luaL_error(L, "there is no glyph file \"%s\" in the firmware", path);
    return add_glyph(L, asset->data, asset->size, path);
}

int load_glyph_svg(lua_State* L) {
    const char* key = luaL_checkstring(L, 1);
    size_t length = 0;
    const char* svg = luaL_checklstring(L, 2, &length);
    return add_glyph(L, reinterpret_cast<const uint8_t*>(svg), length, key);
}

int add_image(lua_State* L, const uint8_t* data, size_t length, const char* what) {
    uint32_t width = 0, height = 0;
    const int32_t id = clover_image_add(device_of(L)->text, data, length, &width, &height);
    if (id < 0) luaL_error(L, "%s is not a PNG or JPEG the device can read", what);
    lua_pushinteger(L, id);
    lua_pushinteger(L, static_cast<int>(width));
    lua_pushinteger(L, static_cast<int>(height));
    return 3;
}

int load_image(lua_State* L) {
    const char* path = luaL_checkstring(L, 1);
    const CloverAsset* asset = find_asset(device_of(L), path);
    if (!asset) luaL_error(L, "there is no image \"%s\" in the firmware", path);
    return add_image(L, asset->data, asset->size, path);
}

// For pictures that arrive while the program runs, such as cover art from the network.
int load_image_data(lua_State* L) {
    size_t length = 0;
    const void* data = lua_isbuffer(L, 1) ? lua_tobuffer(L, 1, &length) : luaL_checklstring(L, 1, &length);
    if (!data) luaL_error(L, "loadImageData needs a buffer or a string");
    return add_image(L, static_cast<const uint8_t*>(data), length, "the data");
}

int unload_image(lua_State* L) {
    clover_image_remove(device_of(L)->text, static_cast<uint32_t>(luaL_checkinteger(L, 1)));
    return 0;
}

void push_offsets(lua_State* L, const uint32_t* offsets, size_t count) {
    lua_createtable(L, static_cast<int>(count), 0);
    for (size_t index = 0; index < count; index++) {
        lua_pushinteger(L, static_cast<int>(offsets[index]));
        lua_rawseti(L, -2, static_cast<int>(index + 1));
    }
}

constexpr size_t kMaxFallbacks = 8;

int shape(lua_State* L) {
    const uint32_t font = slot_of(L, 1);
    const float size = number_of(L, 2);
    size_t length = 0;
    const char* string = luaL_checklstring(L, 3, &length);
    uint32_t fallbacks[kMaxFallbacks];
    size_t fallback_count = 0;
    uint32_t direction = 0;
    const char* language = "";
    size_t language_length = 0;
    if (lua_istable(L, 4)) {
        lua_getfield(L, 4, "Fallback");
        if (lua_istable(L, -1)) {
            fallback_count = lua_objlen(L, -1);
            if (fallback_count > kMaxFallbacks) luaL_error(L, "too many fallback fonts");
            for (size_t index = 0; index < fallback_count; index++) {
                lua_rawgeti(L, -1, static_cast<int>(index + 1));
                fallbacks[index] = static_cast<uint32_t>(lua_tointeger(L, -1));
                lua_pop(L, 1);
            }
        }
        lua_getfield(L, 4, "Direction");
        if (lua_isstring(L, -1)) {
            const char* name = lua_tostring(L, -1);
            direction = strcmp(name, "LeftToRight") == 0 ? 1 : strcmp(name, "RightToLeft") == 0 ? 2 : 0;
        }
        lua_getfield(L, 4, "Language");
        if (lua_isstring(L, -1)) language = lua_tolstring(L, -1, &language_length);
    }
    CloverShaped shaped;
    if (!clover_text_shape(device_of(L)->text, font, size, string, length, fallbacks, fallback_count, direction,
                           language, language_length, &shaped)) {
        luaL_error(L, "the text could not be shaped: is the font loaded, and the text valid UTF-8?");
    }
    lua_createtable(L, 0, 9);
    memcpy(lua_newbuffer(L, shaped.count * 28), shaped.glyphs, shaped.count * 28);
    lua_setfield(L, -2, "Glyphs");
    push_offsets(L, shaped.breaks, shaped.break_count);
    lua_setfield(L, -2, "Breaks");
    push_offsets(L, shaped.hard, shaped.hard_count);
    lua_setfield(L, -2, "Hard");
    const struct {
        const char* name;
        double value;
    } numbers[] = {{"Count", static_cast<double>(shaped.count)}, {"BaseLevel", static_cast<double>(shaped.base_level)},
                   {"Ascent", shaped.ascent},                     {"Descent", shaped.descent},
                   {"LineGap", shaped.line_gap},                  {"Width", shaped.width}};
    for (const auto& number : numbers) {
        lua_pushnumber(L, number.value);
        lua_setfield(L, -2, number.name);
    }
    clover_shaped_free(&shaped);
    return 1;
}

void set_function(lua_State* L, const char* name, lua_CFunction function) {
    lua_pushcfunction(L, function, name);
    lua_setfield(L, -2, name);
}

void set_number(lua_State* L, const char* name, double value) {
    lua_pushnumber(L, value);
    lua_setfield(L, -2, name);
}

void match_compiler_flags() {
    const char* const names[] = {"LuauCallFeedback", "LuauEmitCallFeedback", "LuauCIProto", "LuauPromoteProto",
                                 "LuauVirtualBcBuilder"};
    for (Luau::FValue<bool>* flag = Luau::FValue<bool>::list; flag; flag = flag->next) {
        for (const char* name : names) {
            if (strcmp(flag->name, name) == 0) flag->value = true;
        }
    }
}

int open_clover(lua_State* L) {
    const CloverConfig& config = device_of(L)->config;
    luaL_openlibs(L);

    luaL_newmetatable(L, kLayout);
    lua_newtable(L);
    const luaL_Reg methods[] = {
        {"create", layout_create}, {"style", layout_style},   {"margins", layout_margins},
        {"margin", layout_margin}, {"dirty", layout_dirty},   {"insert", layout_insert},
        {"detach", layout_detach}, {"free", layout_free},     {"grid", layout_grid},
        {"flex", layout_flex},     {"place", layout_place},   {"compute", layout_compute},
    };
    for (const luaL_Reg& method : methods) set_function(L, method.name, method.func);
    lua_setfield(L, -2, "__index");
    lua_pop(L, 1);

    lua_newtable(L);
    lua_setfield(L, LUA_REGISTRYINDEX, kModules);

    lua_newtable(L);
    lua_newtable(L);
    set_number(L, "Width", config.width);
    set_number(L, "Height", config.height);
    set_number(L, "Scale", config.scale);
    lua_setfield(L, -2, "window");
    lua_pushstring(L, "native");
    lua_setfield(L, -2, "layoutEngine");
    lua_pushboolean(L, getenv("CLOVER_NOREUSE") == nullptr);
    lua_setfield(L, -2, "paintReuse");
    set_function(L, "newLayout", new_layout);
    set_function(L, "shape", shape);
    set_function(L, "loadFont", load_font);
    set_function(L, "loadGlyph", load_glyph);
    set_function(L, "loadGlyphSvg", load_glyph_svg);
    set_function(L, "loadImage", load_image);
    set_function(L, "loadImageData", load_image_data);
    set_function(L, "unloadImage", unload_image);
    lua_setglobal(L, "Clover");

    lua_pushcfunction(L, require_module, "require");
    lua_setglobal(L, "require");
    lua_pushcfunction(L, warn, "warn");
    lua_setglobal(L, "warn");
    luaL_sandbox(L);

    load_module(L, "main");
    if (!lua_istable(L, -1)) luaL_error(L, "main must return a table with a frame function");
    lua_getfield(L, -1, "frame");
    if (!lua_isfunction(L, -1)) luaL_error(L, "main must return a table with a frame function");
    device_of(L)->frame_function = lua_ref(L, -1);
    return 0;
}

void release(CloverDevice* device) {
    clover_text_delete(device->text);
    delete[] device->font_ids;
    delete device;
}

}

CloverDevice* clover_device_start(const CloverConfig& config) {
    match_compiler_flags();
    CloverDevice* device = new CloverDevice{{}, 0, 0, nullptr, config, 0, clover_text_new(), new int32_t[config.font_count], {0, 0}};
    for (size_t index = 0; index < config.font_count; index++) device->font_ids[index] = -1;
    clover_text_set_turn(device->text, config.turn);
    clover_text_set_pair(device->text, config.pair);
    device->state = lua_newstate(config.allocate, nullptr);
    if (!device->state) {
        printf("could not create the Luau state\n");
        release(device);
        return nullptr;
    }
    lua_callbacks(device->state)->userdata = device;
    if (lua_cpcall(device->state, open_clover, nullptr) != 0) {
        printf("Luau error: %s\n", lua_tostring(device->state, -1));
        clover_device_stop(device);
        return nullptr;
    }
    return device;
}

void clover_device_pointer(CloverDevice* device, CloverPointer kind, float x, float y, double time) {
    if (device->pointer_count == std::size(device->pointers)) {
        if (kind == CloverPointer::Move) return;
        device->pointer_count--;
    }
    device->pointers[device->pointer_count++] = {kind, x, y, time};
}

int clover_device_frame(CloverDevice* device, double dt, uint16_t* frame, CloverArea* area) {
    lua_State* L = device->state;
    const auto now = [device]() { return device->config.clock ? device->config.clock() : 0; };
    const int64_t started = now();
    lua_settop(L, 0);
    lua_getref(L, device->frame_function);
    lua_pushnumber(L, dt);
    lua_createtable(L, device->pointer_count, 0);
    for (uint32_t index = 0; index < device->pointer_count; index++) {
        const PointerEvent& pointer = device->pointers[index];
        if (pointer.kind != CloverPointer::Move) device->buttons = pointer.kind == CloverPointer::Down ? 1 : 0;
        lua_createtable(L, 0, 6);
        lua_pushstring(L, pointer.kind == CloverPointer::Move   ? "PointerMove"
                          : pointer.kind == CloverPointer::Down ? "PointerDown"
                                                                : "PointerUp");
        lua_setfield(L, -2, "Kind");
        set_number(L, "X", pointer.x / device->config.scale);
        set_number(L, "Y", pointer.y / device->config.scale);
        set_number(L, "Time", pointer.time);
        set_number(L, "Buttons", device->buttons);
        if (pointer.kind != CloverPointer::Move) set_number(L, "Button", 1);
        lua_rawseti(L, -2, index + 1);
    }
    device->pointer_count = 0;
    if (lua_pcall(L, 2, 1, 0) != 0) {
        printf("Luau error: %s\n", lua_tostring(L, -1));
        return -1;
    }
    if (lua_isnil(L, -1)) return 0;
    const int64_t scripted = now();
    if (!frame && device->config.acquire) frame = device->config.acquire();
    const int64_t drawing = now();
    size_t length = 0;
    const void* list = lua_tobuffer(L, -1, &length);
    const size_t pixels = static_cast<size_t>(device->config.width) * device->config.height;
    if (device->config.redraw_all) {
        clover_text_forget(device->text);
    }
    int32_t drawn[4] = {0, 0, 0, 0};
    const int32_t result = list ? clover_render(device->text, static_cast<const uint8_t*>(list), length,
                                                device->config.turns, frame, pixels, drawn)
                                : -1;
    if (result < 0) {
        printf("the frame could not be drawn\n");
        return -1;
    }
    if (area) *area = {drawn[0], drawn[1], drawn[2], drawn[3]};
    device->times = {scripted - started, now() - drawing};
    return result;
}

CloverTimes clover_device_times(CloverDevice* device) {
    return device->times;
}

int clover_device_heap(CloverDevice* device) {
    return lua_gc(device->state, LUA_GCCOUNT, 0);
}

uint32_t clover_device_checksum(const uint16_t* frame, size_t pixels) {
    uint32_t hash = 2166136261u;
    for (size_t index = 0; index < pixels; index++) hash = (hash ^ frame[index]) * 16777619u;
    return hash;
}

void clover_device_stop(CloverDevice* device) {
    lua_close(device->state);
    release(device);
}
