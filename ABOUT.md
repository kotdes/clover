# Clover

> Clover is still early in development, so expect breaking changes. Support for small devices such as the ESP32-P4 is experimental.

Clover is an opinionated, GPU-accelerated UI runtime for building applications in Luau. It uses a declarative, Fusion- and Vide-style approach to build interface trees and application state, with reactive state management so interfaces redraw automatically when state changes.

The runtime is structured as a clean pipeline with one strict seam: the **binary draw list**. Everything above the draw list is shared across every target, with the ability to swap out the renderer for different platforms.

```text
Luau (State + Elements + Scene)
  │  style buffer (128 B/node)
  ▼
Taffy 0.15 (no_std + alloc) ──▶ bounds buffer (32 B/node)
  │
  ▼
DrawList (48 B header + 64 B items)
  ├──▶ Desktop: wgpu WGSL pipelines (GPU)
  └──▶ Embedded / --software: clover-core tiled rasteriser (CPU)
```

## Luau first

Clover uses a hybrid architecture.

Luau is used for UI and high-level application logic, whereas Rust is used for rendering, heavy compute, and hardware/OS access.

One of the principles when designing Clover is that application and UI logic should always be written in Luau where possible, and only pushed into Rust where direct hardware access is required or where Luau isn't the right tool (audio processing, low-level graphics, and so on).

The result is UI code in a fast, fluid, forgiving language. It is great for rapid iteration and prototyping, with the DX features that matter such as hot module reload, sandboxing, and more.

## Elements

Interfaces are built from elements such as `Frame` and `Text`, each taking a table of properties. This is similar to creating instances on Roblox with declarative libraries like Fusion or React Luau.

Property naming largely follows Roblox conventions (`BackgroundColor3`, `TextSize`), with one deliberate difference: Clover uses [`taffy`](https://github.com/DioxusLabs/taffy) for flexbox layout, so alignment is expressed with `AlignItems`, `JustifyContent`, and friends rather than Roblox's `UIListLayout` and `UIGridLayout`.

For example, a button that counts its clicks:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")
local State = require("@clover/state/state")

local Frame, Text, Children = Elements.Frame, Elements.Text, Elements.Children

Fonts.add("Inter", "Inter-Regular.ttf") -- (1)

return App.mount(function(scope)
	local count = scope:Value(0)

	return Frame {
		Size = { "fill", "fill" },
		Layout = { AlignItems = "Center", JustifyContent = "Center" },
		[Children] = {
			Frame {
				Padding = { 10, 16 },
				CornerRadius = 10,
				BackgroundColor3 = Color3.fromHex("#2f6fed"),
				Cursor = "pointer",
				OnClick = function()
					count:set(State.peek(count) + 1)
				end,
				[Children] = {
					Text {
						Text = scope:Computed(function(use) -- (2)
							return `Clicks: {use(count)}`
						end),
						TextColor3 = Color3.fromHex("#ffffff"),
					},
				},
			},
		},
	}
end)
```

1. The font file sits in the same folder as your script.
2. The label updates by itself whenever `count` changes.

## Reactive state

Wrap anything that can change in a state object, and any element that reads it updates automatically. This is similar to how Fusion works on Roblox. Computed state can be derived from other state objects and updates whenever any of its dependencies change.

Read state with `use` inside a computed so the dependency is tracked, and with `peek` when you want the current value without subscribing (for example, inside an event handler).

## Beyond drawing

Apps usually need more than boxes and text. Clover also includes:

- Text input, scrolling, images, and icons.
- Translations, including right-to-left languages.
- Accessibility, including VoiceOver on macOS.
- Menus, dialogs, and notifications on macOS.

When Luau isn't the right tool (playing audio, for example), you can add native code in Rust as an extension and call it from Luau. Here's a code snippet:


```rust
use clover::script::{Context, Extension};
use clover::system::{HostEvent, UserEvent};

struct AudioExtension;

impl Extension for AudioExtension {
    fn register(&self, ctx: &Context) -> mlua::Result<()> {
        let audio = ctx.lua.create_table()?;
        let proxy = ctx.proxy.clone();
        audio.set("play", ctx.lua.create_function(move |_, track: String| {
            let _ = proxy.send_event(UserEvent::Host(HostEvent {
                name: "AudioStarted".into(),
                id: 0,
                text: Some(track),
                items: Vec::new(),
                flag: None,
            }));
            Ok(())
        })?)?;
        ctx.clover.set("audio", audio)
    }
}

fn main() -> std::process::ExitCode {
    clover::run(vec![Box::new(AudioExtension)])
}
```

```luau
Clover.audio.play("intro.flac")
```
