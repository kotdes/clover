idf_component_register(
    SRCS "main.cpp"
    PRIV_REQUIRES luau esp_timer
    EMBED_FILES "../generated/bytecode/bench.luac")
