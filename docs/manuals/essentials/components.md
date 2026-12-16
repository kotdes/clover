# Components
In this section, we will learn to write a piece of interface once and use it many times. We will then use two components that come with Clover: `TextBox` and `ScrollArea`.

## Your First Component
Here is a secret: there is nothing special to learn. A component is a function that returns an element. You already wrote one in [Layout](./layout.md), when you made `box`.

A button is a good one to start with:

```luau
local function Button(scope: any, props: { Label: string, OnClick: () -> () })
	local hovered = scope:Value(false)

	return Frame {
		Padding = { 8, 12 },
		CornerRadius = 8,
		Cursor = "pointer",
		Focusable = true,
		BackgroundColor3 = scope:Computed(function(use)
			local base = Color3.fromHex("#2f6fed")
			return if use(hovered) then base:Lighten(0.07) else base
		end),
		OnClick = props.OnClick,
		OnPointerEnter = function()
			hovered:set(true)
		end,
		OnPointerLeave = function()
			hovered:set(false)
		end,
		[Children] = {
			Text { Text = props.Label, TextColor3 = Color3.fromHex("#ffffff") },
		},
	}
end
```

And using it takes one line:

```luau
Button(scope, { Label = "Save", OnClick = save })
```

A few habits that will serve you well:

- Take `scope` first, so the component can create its own state.
- Take everything else in one `props` table, so you can read what each thing means where you use it.
- Keep state inside the component when only the component cares. Nobody else needs to know that the button is being hovered.

`Focusable = true` lets people reach the button with the **Tab** key and press it with **Enter** or **Space**. It costs one line and makes your app usable without a mouse.

## Moving It Into Its Own File
Once a component is used in more than one place, give it a file of its own. Create `button.luau` next to `main.luau`, move the function there along with the libraries it needs, and finish the file with `return Button`. Then, in `main.luau`:

```luau
local Button = require("./button")
```

## TextBox and ScrollArea
Some things are harder than they look. A text field has to handle the cursor, selecting, copy and paste, undo and typing in other languages. Clover has done that for you.

Let’s use it, together with `ScrollArea`, to make a small note list. Type something, press **Enter** and it joins the list:

```luau
local App = require("@clover/ui/app")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")
local ScrollArea = require("@clover/components/scrollarea")
local State = require("@clover/state/state")
local TextBox = require("@clover/components/textbox")

local Frame, Text, Children = Elements.Frame, Elements.Text, Elements.Children

local SYSTEM_FONTS = { macos = "Helvetica Neue", windows = "Segoe UI", linux = "Noto Sans" }

Fonts.add("System", { Family = SYSTEM_FONTS[Clover.system.Platform] })

return App.mount(function(scope, app)
	local draft = scope:Value("")
	local notes = scope:Value({ "My first note" })

	local rows = scope:ForValues(notes, function(use, scope, note)
		return Text { Text = note }
	end)

	return Frame {
		Size = { "fill", "fill" },
		Padding = 16,
		Layout = { Gap = 12 },
		[Children] = {
			TextBox(scope, {
				Value = draft,
				Placeholder = "Write a note",
				Size = { "fill", 36 },
				OnSubmit = function(note)
					if note == "" then
						return
					end
					local nextNotes = table.clone(State.peek(notes))
					table.insert(nextNotes, note)
					notes:set(nextNotes)
					draft:set("")
				end,
			}),
			ScrollArea(scope, {
				Size = { "fill", "fill" },
				Children = { rows },
			}),
		},
	}
end)
```

Add enough notes to run past the bottom of the window, and you will find that you can scroll.

Two things to notice:

- `TextBox` reads and writes the `Value` you give it. Setting `draft` to `""` is all it takes to clear the field.
- Both are called just like our `Button`: `scope` first, then a table of properties.

## Next Step
Sometimes Luau alone is not enough. When that day comes, read [Rust Extensions](./rust-extensions.md).
