<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/logo-dark.svg">
    <img src=".github/logo-light.svg" alt="Clover" width="320">
  </picture>
</h1>

> As project matures, Clover will soon be transferred to a new organisation hosting Clover and relevant works. Windows & Linux support is not fully implemented yet.

Because Luau should be making your UI. See [About Clover](ABOUT.md) for more information.

## What

Clover is an opinionated, declarative and GPU-first UI runtime for Luau with a Rust-based host. Documentation will be added as the project matures.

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

`compile` will export optimised `.luac` bytecode (via Luau's compiler, using optimization level 2 with debug metadata stripped) and copy non-Luau files unchanged.

## Who

Ben Ku (kitsuu-ne) <git@benku.design> - https://www.benku.design for KotDes Labs.
7kayoh <git@7kayoh.net> - https://7kayoh.net for KotDes Labs.

## License

MIT, see [LICENSE](LICENSE).
