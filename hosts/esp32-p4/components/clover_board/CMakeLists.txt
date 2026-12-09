idf_component_register(
    SRCS "clover_board.cpp" "core_check.c" "sim_lcd.cpp" "ppa_turn.cpp" "second_core.cpp" "panel.cpp" "touch.cpp"
    INCLUDE_DIRS include
    PRIV_INCLUDE_DIRS "."
    REQUIRES clover_device clover_core
    PRIV_REQUIRES esp_timer esp_lcd esp_driver_spi esp_driver_gpio esp_driver_ppa esp_driver_i2c)

# The program comes from the project's own clover_bundle(), so the symbols it defines resolve at link time.
if(CLOVER_SIM_LCD35)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE CLOVER_SIM_LCD35)
endif()

# Turns frames with the PPA: -DCLOVER_PPA=1. Not yet run on any hardware, and esp32sim does not model the
# rotation, where it hangs at the first frame.
if(CLOVER_PPA)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE CLOVER_PPA)
endif()
