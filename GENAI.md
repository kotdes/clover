# Generative AI (GenAI)

This project uses a traffic light system (Green / Amber / Red) to moderate ethical and safe GenAI usage, mainly due to the risk profile varies wildly across the codebase.

## [Green] Allowed freely (normal review)

This is where low-risk work where mistakes are easy to catch visually or
mechanically:
- Docs & guides: estuary-docs, README.md, API tables, release
notes, and clarifying explanations.
- Examples & UI demos: examples/, umbra/ gallery screens, and Luau
UI prototyping.
- Tests & fixtures: Unit tests (tests/state/, tests/draw/,
tests/ui/), layout test cases, and input replay scripts.
- Mechanical edits: Type definitions (types/clover.d.luau),
repetitive boilerplate, formatting, and small scoped cleanups.

## [Amber] Allowed with disclosure & strict human verification

Medium-risk areas where AI can draft or assist, provided the
author understands every line, verifies it manually, and discloses
AI use in the PR/commit:
- Luau runtime & components: src/luau/ui/, src/luau/state/,
src/luau/components/ (reactive graph invariants, focus/a11y, IME,
and text shaping edge cases are subtle).
- Desktop Rust host & shaders: src/rs/render/, WGSL shaders, and
src/rs/platform/ (macOS chrome, menus, dialogs, VoiceOver—must be
tested on real hardware, not just cargo check).
- Tooling & build glue: scripts/, CMake/Cargo packaging, and
esp32-p4/tools/.

When using GenAI within the amber area, the following procedures should be carried out:
1. Disclose GenAI assistance (e.g. PR checkbox or Assisted-by: commit
trailer).
2. Be able to explain why the code is correct without deferring to
the model.
3. Run the relevant checks (cargo test, scripts/check.sh, and
visual/hardware checks where applicable).

## [Red] Human-authored only, no AI-generated code is allowed.

High-risk boundaries where silent bugs, UB, security holes, or
licensing issues are expensive to catch:
- Unsafe Rust, C/C++ FFI & embedded hardware: esp32-p4/ffi/,
clover_board/, clover_device/, DMA/panel/touch drivers, and raw
pointer/buffer code.
- Security & OS boundaries: Clover.storage path validation,
Clover.shell.openUrl allowlists, shell/AppleScript escaping, and
filesystem access.
- Core wire format & rendering invariants: core/core/src/ (the 64-
byte DrawList binary layout, no_std rasteriser hot loops, and
bitmap font binary format).
- Licensing & attribution: Vendored third-party code or anything that risks pulling in
due to incompatible licenses.
- Drive-by AI PRs: Submitting unreviewed generated diffs you
haven't read, tested, or can't defend in review.
