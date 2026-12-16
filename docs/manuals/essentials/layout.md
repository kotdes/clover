# Layout
In this section, we will learn how to decide where things go. We will do it by building the skeleton of a small app: a toolbar at the top, a sidebar on the left and the content filling the rest.

If you have written CSS flexbox before, you are going to feel at home. If you have not, that is completely fine, as there are only a few ideas to learn and we will meet them one at a time.

## Rows and Columns
A `Frame` arranges its children in one direction. By default it is a **column**, so they stack from top to bottom. Ask for a **row**, and they sit side by side.

Start a blank project and put this in `main.luau`:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")

local Frame, Children = Elements.Frame, Elements.Children

local function box(colour: string)
	return Frame {
		Size = { 80, 80 },
		CornerRadius = 8,
		BackgroundColor3 = Color3.fromHex(colour),
	}
end

return App.mount(function(scope, app)
	return Frame {
		Size = { "fill", "fill" },
		Padding = 16,
		Layout = { Direction = "Row", Gap = 12 },
		[Children] = {
			box("#2f6fed"),
			box("#e8a33d"),
			box("#3aa76d"),
		},
	}
end)
```

You should see three squares in a row. Notice `box`: it is just a function that returns a `Frame`, so we do not have to write the same thing three times.

Two words are worth knowing here:

- `Gap` is the space **between** children.
- `Padding` is the space **inside** a `Frame`, between its edges and its children.

Now change `"Row"` to `"Column"` and save. Watch what happens, then change it back.

## Lining Things Up
Two properties of `Layout` decide where the children sit. The easiest way to keep them apart is to ask which way your `Frame` is going:

| Property         | Moves children…                        | Values |
|------------------|----------------------------------------|--------|
| `JustifyContent` | **along** the direction (left to right in a row) | `Start`, `Center`, `End`, `SpaceBetween`, `SpaceAround`, `SpaceEvenly` |
| `AlignItems`     | **across** the direction (top to bottom in a row) | `Start`, `Center`, `End`, `Stretch` |

Try this, and then experiment with the other values:

```luau
Layout = { Direction = "Row", Gap = 12, JustifyContent = "SpaceBetween", AlignItems = "Center" },
```

Nobody remembers which is which on the first day. Change one, look at the window, and it will stick.

## Sizing
`Size = { width, height }` takes four kinds of values:

| Value    | What you are asking for                  |
|----------|------------------------------------------|
| `120`    | Exactly this many points                 |
| `"50%"`  | Half of the parent                       |
| `"auto"` | Only as big as the contents need         |
| `"fill"` | Whatever room is left                    |

`"fill"` is the one that makes a layout feel like an app. A sidebar has a fixed width, and the content takes whatever remains, however big the window is.

## The App Skeleton
Let’s put all of that to use:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")

local Frame, Children = Elements.Frame, Elements.Children

return App.mount(function(scope, app)
	return Frame {
		Size = { "fill", "fill" },
		Padding = 12,
		Layout = { Gap = 12 },
		BackgroundColor3 = Color3.fromHex("#e9ecf1"),
		[Children] = {
			-- Toolbar
			Frame {
				Size = { "fill", 48 },
				CornerRadius = 10,
				BackgroundColor3 = Color3.fromHex("#ffffff"),
			},
			-- Everything under the toolbar
			Frame {
				Size = { "fill", "fill" },
				Layout = { Direction = "Row", Gap = 12 },
				[Children] = {
					-- Sidebar
					Frame {
						Size = { 200, "fill" },
						CornerRadius = 10,
						BackgroundColor3 = Color3.fromHex("#ffffff"),
					},
					-- Content
					Frame {
						Size = { "fill", "fill" },
						CornerRadius = 10,
						BackgroundColor3 = Color3.fromHex("#ffffff"),
					},
				},
			},
		},
	}
end)
```

Resize the window and watch. The toolbar stays 48 points tall, the sidebar stays 200 points wide, and the content stretches to take the rest. You did not have to calculate anything.

The trick is nesting: a column holding a toolbar and a row, and that row holding a sidebar and the content. When a layout looks complicated, try to see which rows and columns it is made of.

## When Something Should Not Follow the Flow
Now and then you want an element to sit in a particular spot, like a little dot in the corner of an icon. Set `Absolute = true` and give it a `Position`:

```luau
Frame {
	Absolute = true,
	Position = { Top = 8, Right = 8 },
	Size = { 10, 10 },
	CornerRadius = 5,
	BackgroundColor3 = Color3.fromHex("#e5484d"),
}
```

It is measured from its parent, and its siblings carry on as if it were not there. Use it sparingly, as rows and columns cope with resizing far better than fixed positions do.

## Next Step
Our skeleton is in the right shape but it is rather plain. Let’s fix that in [Styling](./styling.md).
