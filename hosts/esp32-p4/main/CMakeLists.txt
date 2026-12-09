idf_component_register(
    SRCS "main.cpp" "core_check.c" "sim_lcd.cpp" "ppa_turn.cpp" "second_core.cpp" "panel.cpp" "touch.cpp" "../generated/modules.cpp"
    INCLUDE_DIRS "."
    PRIV_REQUIRES clover_core clover_device esp_timer esp_lcd esp_driver_spi esp_driver_gpio esp_driver_ppa esp_driver_i2c)

if(CLOVER_SIM_LCD35)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE CLOVER_SIM_LCD35)
endif()

# Turns frames with the PPA: build.sh -DCLOVER_PPA=1. Not yet run on any hardware, and esp32sim does not model the
# rotation, where it hangs at the first frame.
if(CLOVER_PPA)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE CLOVER_PPA)
endif()
