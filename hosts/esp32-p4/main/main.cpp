#include <cstdio>
#include <cstdlib>

#include "esp_heap_caps.h"
#include "esp_timer.h"
#include "lua.h"
#include "lualib.h"

extern const char bytecode_start[] asm("_binary_bench_luac_start");
extern const char bytecode_end[] asm("_binary_bench_luac_end");

namespace {

// Luau's heap lives in PSRAM.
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
    lua_State* state = lua_newstate(allocate, nullptr);
    if (!state) {
        printf("could not create the Luau state\n");
        return;
    }
    luaL_openlibs(state);
    luaL_sandbox(state);
    report("VM ready");

    const int64_t started = esp_timer_get_time();
    if (luau_load(state, "=bench", bytecode_start, bytecode_end - bytecode_start, 0) != 0 ||
        lua_pcall(state, 0, 2, 0) != 0) {
        printf("Luau error: %s\n", lua_tostring(state, -1));
    } else {
        printf("bench: sum %.0f in %lld us\n", lua_tonumber(state, -2),
               static_cast<long long>(esp_timer_get_time() - started));
    }
    report("after");
    printf("Luau heap: %d KB\n", lua_gc(state, LUA_GCCOUNT, 0));
    lua_close(state);
}
