#include "second_core.h"

#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"

namespace {

constexpr uint32_t kStack = 48 * 1024;

SemaphoreHandle_t started;
SemaphoreHandle_t finished;
void (*waiting_job)(void*, uint32_t);
void* waiting_context;

void worker(void*) {
    for (;;) {
        xSemaphoreTake(started, portMAX_DELAY);
        waiting_job(waiting_context, 1);
        xSemaphoreGive(finished);
    }
}

}  // namespace

bool second_core_start() {
    started = xSemaphoreCreateBinary();
    finished = xSemaphoreCreateBinary();
    const BaseType_t other = 1 - xPortGetCoreID();
    return started && finished &&
           xTaskCreatePinnedToCore(worker, "draw", kStack, nullptr, uxTaskPriorityGet(nullptr), nullptr, other) ==
               pdPASS;
}

void second_core_pair(void (*job)(void* context, uint32_t part), void* context) {
    waiting_job = job;
    waiting_context = context;
    xSemaphoreGive(started);
    job(context, 0);
    xSemaphoreTake(finished, portMAX_DELAY);
}
