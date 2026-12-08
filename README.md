<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/logo-dark.svg">
    <img src=".github/logo-light.svg" alt="Clover" width="320">
  </picture>
</h1>

Because Luau should be making your UI.

## What

Clover is an opinionated, declarative and GPU-first UI runtime for Luau with a Rust-based host.

## How

Build the binary using Cargo.

```
cargo build --release
```

The binary will be located at `target/release/clover` (or `target/debug/clover` if you built without `--release`). Example usage:

```
clover <script.luau|script.luac> [--watch] [--snapshot out.png [--software] [--size WxH] [--scale N] [--time T] [--warmup N] [--replay events.txt] | --bench N [--software] | --run]
clover compile <source-directory> <output-directory>
```

`compile` emits optimized `.luac` bytecode (via Luau's compiler at optimization level 2 with debug metadata stripped) and copies
non-Luau files unchanged.

## Who

Ben Ku (kitsuu-ne) <git@benku.design> - https://www.benku.design for KotDes Labs.

## License

MIT, see [LICENSE](LICENSE).