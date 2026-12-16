# Building a Counter
In this section, we will build a button that counts how many times you have clicked it. It is a small app, but by the end of it you will have shown text on screen, responded to a click and made the interface update by itself. Most of what you build later is these three things, over and over.

Take your time with this one. We will add a few lines, run it, look at what happened, and then carry on.

## Before We Start
Create a new project and choose the **Blank** template:

```shellscript
clover new counter
cd counter
clover main.luau --watch
```

Leave that last command running and keep the window somewhere you can see it. Every time you save `main.luau`, the window reloads, so you can watch your app grow as you type.

Now delete everything in `main.luau`. We are going to write it together, from nothing.

## Showing Some Text
Before Clover can draw any text, it needs to know which font to use. It will not guess for you, so let’s tell it:

```luau
local App = require("@clover/ui/app")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")

local Text = Elements.Text

local SYSTEM_FONTS = { macos = "Helvetica Neue", windows = "Segoe UI", linux = "Noto Sans" }

Fonts.add("System", { Family = SYSTEM_FONTS[Clover.system.Platform] })

return App.mount(function(scope, app)
	return Text {
		Text = "Hello!",
	}
end)
```

Save it, and you should see `Hello!` sitting in the top left corner.

Let’s go through the new part. `Fonts.add` takes a name that *you* choose, and where to find the font. Here we borrow one that your computer already has, which is why there is a small table of font names, one for each platform. The first font you add becomes the default, so we do not need to mention it again.

> Would you rather ship your own font? Put the file next to `main.luau` and write `Fonts.add("Inter", "Inter-Regular.ttf")` instead.

## Putting It in the Middle
Text in a corner is not much of an app. To move it, we place it inside a `Frame` and ask the `Frame` to centre whatever it holds.

Change the top and the bottom of your script to this:

```luau
local App = require("@clover/ui/app")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")

local Frame, Text, Children = Elements.Frame, Elements.Text, Elements.Children

local SYSTEM_FONTS = { macos = "Helvetica Neue", windows = "Segoe UI", linux = "Noto Sans" }

Fonts.add("System", { Family = SYSTEM_FONTS[Clover.system.Platform] })

return App.mount(function(scope, app)
	return Frame {
		Size = { "fill", "fill" },
		Layout = { AlignItems = "Center", JustifyContent = "Center" },
		[Children] = {
			Text {
				Text = "Hello!",
			},
		},
	}
end)
```

Two things happened here:

- `[Children]` is how you put elements inside other elements. If you have used Fusion, this is the one you already know.
- `Layout` describes how a `Frame` arranges its children. `AlignItems` centres them from side to side, and `JustifyContent` centres them from top to bottom.

## Making It Look Like a Button
Now let’s give our text a body. We will wrap it in another `Frame` with some space around it, rounded corners and a colour. Add `Color3` with your other libraries:

```luau
local Color3 = require("@clover/draw/color3")
```

Then replace the `Text` inside `[Children]` with this:

```luau
Frame {
	Padding = { 10, 16 },
	CornerRadius = 10,
	BackgroundColor3 = Color3.fromHex("#2f6fed"),
	Cursor = "pointer",
	[Children] = {
		Text {
			Text = "Clicks: 0",
			TextColor3 = Color3.fromHex("#ffffff"),
		},
	},
},
```

`Padding = { 10, 16 }` leaves 10 points above and below the text, and 16 on each side. `Cursor = "pointer"` turns your mouse into a hand when it is over the button, which quietly tells people they can click it.

Go on, click it. Nothing happens, and that is expected. We have not told it what to do yet.

## Remembering the Count
To count clicks, we need somewhere to keep the number. You might reach for an ordinary variable, like `local count = 0`. The trouble is that Clover would have no way of knowing when you changed it, so the text on screen would stay the same.

Instead, we ask `scope` for a `Value`:

```luau
local count = scope:Value(0)
```

Think of it as a box with a number in it, one that tells everyone who is interested whenever the number changes. We also need a way to read it outside of the interface, so require `State`:

```luau
local State = require("@clover/state/state")
```

Now two small changes. First, give the button something to do when it is clicked:

```luau
OnClick = function()
	count:set(State.peek(count) + 1)
end,
```

Read it from the inside out: look at the number (`State.peek`), add one, and put it back (`count:set`).

Second, make the text depend on that number. A `Computed` is a value worked out from other values:

```luau
Text = scope:Computed(function(use)
	return `Clicks: {use(count)}`
end),
```

`use(count)` does two jobs: it reads the number, and it remembers that this text cares about it. Whenever `count` changes, the text is worked out again. You never have to update the label yourself.

## Putting It All Together
Here is the whole thing. If yours does not work, compare it with this one line by line, as a missing comma is the usual culprit:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")
local State = require("@clover/state/state")

local Frame, Text, Children = Elements.Frame, Elements.Text, Elements.Children

local SYSTEM_FONTS = { macos = "Helvetica Neue", windows = "Segoe UI", linux = "Noto Sans" }

Fonts.add("System", { Family = SYSTEM_FONTS[Clover.system.Platform] })

return App.mount(function(scope, app)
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
						Text = scope:Computed(function(use)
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

Click away. You have built your first app with Clover!

> This is also what the **Counter** template of `clover new` gives you, so now you know what every line in it does.

## Try It Yourself
Before moving on, have a go at these. There is no wrong answer, and breaking things is a good way to learn:

1. Make the button count down instead of up.
2. Add a second button that sets the count back to zero.
3. Show `Click me!` instead of `Clicks: 0` before the first click.

## Next Step
You have placed one button in the middle of a window. To place many things exactly where you want them, read [Layout](../essentials/layout.md).
