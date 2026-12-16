# Styling
In this section, we will make things look nice. We will take one plain card and improve it a step at a time, and then teach it to follow your system’s dark mode.

In Clover, the style of an element lives on the element itself. There is no separate style sheet to hunt through: if you want to know why something looks the way it does, look at its properties.

## A Plain Card
Start with this:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")

local Frame, Text, Children = Elements.Frame, Elements.Text, Elements.Children

local SYSTEM_FONTS = { macos = "Helvetica Neue", windows = "Segoe UI", linux = "Noto Sans" }

Fonts.add("System", { Family = SYSTEM_FONTS[Clover.system.Platform] })

return App.mount(function(scope, app)
	return Frame {
		Size = { "fill", "fill" },
		Layout = { AlignItems = "Center", JustifyContent = "Center" },
		BackgroundColor3 = Color3.fromHex("#e9ecf1"),
		[Children] = {
			Frame {
				Size = { 280, "auto" },
				Padding = 16,
				Layout = { Gap = 4 },
				BackgroundColor3 = Color3.fromHex("#ffffff"),
				[Children] = {
					Text { Text = "Buy groceries", TextSize = 17, TextColor3 = Color3.fromHex("#1c1c1e") },
					Text { Text = "Milk, eggs and coffee", TextColor3 = Color3.fromHex("#6b7280") },
				},
			},
		},
	}
end)
```

Look at the two pieces of text. The title is bigger and darker, and the description is lighter. That difference alone tells your eyes what to read first.

## Corners and Edges
Add these to the card, one at a time, saving after each:

```luau
CornerRadius = 14,
CornerSmoothing = 0.6,
Outline = { Color3 = Color3.fromHex("#d5d9e0"), Thickness = 1 },
```

- `CornerRadius` rounds the corners.
- `CornerSmoothing` goes from `0` to `1`. It eases the curve into the straight edge, and `0.6` gives you the soft look you may know from iOS.
- `Outline` draws a line just inside the edge. It never changes the size of the element.

### Corners Inside Corners
Put a rounded box inside a rounded card, give both the same radius, and something looks slightly off, even if you cannot say why. The inner curve should be tighter than the outer one. Rather than working it out yourself, ask for `"concentric"`:

```luau
Frame {
	Size = { "fill", 80 },
	CornerRadius = "concentric",
	BackgroundColor3 = Color3.fromHex("#f1f3f6"),
}
```

Place it in the card’s `[Children]`, and change the card’s `Padding` to `8`. The box takes the card’s radius minus the space around it, so `14 - 8` gives it corners of `6`. Try a few different `Padding` values and watch the inner corners follow.

> If the padding is as large as the radius or larger, the inner corners come out square. That is expected, as they are far enough inside not to need a curve.

## Shadows
A shadow lifts an element off the page:

```luau
Shadow = { Color3 = Color3.fromHex("#000000"), Transparency = 0.85, Blur = 24, OffsetY = 8 },
```

A little goes a long way. A card that floats above the page is a good place for one, and every row of a long list usually is not.

## Light and Dark
Many people use their computer in dark mode, and it is kind to follow along. You may remember `app.system`, which tells us about the user’s system. It is a state object, so we can `use` it inside a `Computed`.

Rather than sprinkling `if` statements everywhere, keep your colours in one place:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")

local Frame, Text, Children = Elements.Frame, Elements.Text, Elements.Children

local SYSTEM_FONTS = { macos = "Helvetica Neue", windows = "Segoe UI", linux = "Noto Sans" }

Fonts.add("System", { Family = SYSTEM_FONTS[Clover.system.Platform] })

local THEMES = {
	Light = {
		Canvas = Color3.fromHex("#e9ecf1"),
		Card = Color3.fromHex("#ffffff"),
		Title = Color3.fromHex("#1c1c1e"),
		Body = Color3.fromHex("#6b7280"),
	},
	Dark = {
		Canvas = Color3.fromHex("#121316"),
		Card = Color3.fromHex("#1f2126"),
		Title = Color3.fromHex("#f4f4f5"),
		Body = Color3.fromHex("#9ca3af"),
	},
}

return App.mount(function(scope, app)
	local function themed(name: string)
		return scope:Computed(function(use)
			local theme = if use(app.system).Theme == "Dark" then THEMES.Dark else THEMES.Light
			return theme[name]
		end)
	end

	return Frame {
		Size = { "fill", "fill" },
		Layout = { AlignItems = "Center", JustifyContent = "Center" },
		BackgroundColor3 = themed("Canvas"),
		[Children] = {
			Frame {
				Size = { 280, "auto" },
				Padding = 16,
				Layout = { Gap = 4 },
				CornerRadius = 14,
				CornerSmoothing = 0.6,
				BackgroundColor3 = themed("Card"),
				[Children] = {
					Text { Text = "Buy groceries", TextSize = 17, TextColor3 = themed("Title") },
					Text { Text = "Milk, eggs and coffee", TextColor3 = themed("Body") },
				},
			},
		},
	}
end)
```

Switch your system between light and dark while this is running. The app follows straight away, without a restart.

The idea worth keeping is that your elements ask for `"Card"` or `"Title"`, never for a particular colour. When you want to change the look of your app later, you only need to change the table at the top.

> Check that your text is easy to read in both themes. `foreground:MeetsWCAG(background)` can tell you if the contrast is high enough.

## Next Step
Your app looks good. Now let’s make it move in [State and Animation](./state-and-animation.md).
