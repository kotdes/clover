# Layout engine

A flexbox layout engine in Luau. It is a copy of [Flow](https://github.com/BrookenRecord/Flow) (commit `973ac39`), which is a Luau port of Yoga 1.19.0 by way of Typeflex. Both are MIT licensed. The two licences are in this folder.

## Changes from upstream

- `script.Parent` requires are plain relative requires. The two packages are folders, `yoga/` (was `yoga-sys`) and `flow/`. Each `init.luau` is now `root.luau`.
- `LuauPolyfill` is replaced by `polyfill.luau`, which has only the few functions the engine uses.
- `YGNode.measure` and `YGNode.baseline` call their callbacks with `.` and not `:`. Upstream passed the node as an extra first argument, which no caller wants: Yoga's callbacks take `(width, widthMode, height, heightMode)`.
- Nothing else is changed. The engine is not reformatted, so `.styluaignore` skips it.

## Tests

`tests/layout/` holds the 242 generated cases from upstream. Upstream makes them from HTML fixtures rendered in Chrome, so the expected layouts come from a browser. Run them with:

```sh
cargo run --release -- --run tests/layout/run.luau
```

Result at the time of writing: 242 passed, 0 failed (6,864 asserts). `tests/layout/bench.luau` times layout on large trees.

## Speed

A synthetic tree of rows with three children each, with no text measuring, run through Clover's own host in release mode. The numbers move by about 30% from run to run on the same machine.

| Nodes | Full layout | One leaf changed | Nothing changed |
| --- | --- | --- | --- |
| 2,001 | 150 to 170 ms | 35 to 40 ms | under 0.1 ms |
| 10,001 | 770 to 900 ms | 180 to 230 ms | under 0.1 ms |

Luau native code generation was tried and gave no measurable gain, so these are interpreter numbers. It was not checked that code generation compiled the engine at all.

This is enough for screens of a few hundred nodes and for virtualised lists. It is not enough for animating a layout property over thousands of nodes, or for a full relayout of a very large window.

## Gaps

- **No `gap`.** This is Yoga 1.19, from before gutter support. `Layout.Gap` in `docs/elements.md` needs it ported from a newer Yoga.
- **No grid.**

## Direction

The node API here is Yoga's. Native Yoga has the same API, so the engine could later run in the host behind the same calls, which would be far faster and would add `gap`. Code outside this folder should call a thin wrapper and not the vendored files, so the engine can be swapped.
