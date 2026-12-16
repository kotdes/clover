# State and Animation
You have already met `Value` and `Computed`. In this section, we will use them to build a list you can add to, and then make things move smoothly.

## A Quick Recap

| Tool                   | What it is for                                   |
|------------------------|--------------------------------------------------|
| `scope:Value(x)`       | Something that changes, such as a count          |
| `scope:Computed(fn)`   | Something worked out from other state            |
| `State.peek(state)`    | Reading a value once, such as inside a click     |
| `use(state)`           | Reading a value *and* following its changes      |

The last two trip up almost everyone at first, so here is the rule of thumb. Inside a `Computed`, use `use`. Inside a click or any other event, use `State.peek`. If something on screen refuses to update, check whether you used `peek` where you meant `use`.

## Lists
Say we have a list of tasks. We want one row for each, and a new row whenever a task is added. That is what `ForValues` does:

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
	local tasks = scope:Value({ "Water the plants", "Reply to Sam" })

	local rows = scope:ForValues(tasks, function(use, scope, name)
		return Frame {
			Size = { "fill", "auto" },
			Padding = 12,
			CornerRadius = 10,
			BackgroundColor3 = Color3.fromHex("#ffffff"),
			[Children] = { Text { Text = name } },
		}
	end)

	return Frame {
		Size = { "fill", "fill" },
		Padding = 16,
		Layout = { Gap = 8 },
		BackgroundColor3 = Color3.fromHex("#e9ecf1"),
		[Children] = {
			rows,
			Frame {
				Padding = { 8, 12 },
				CornerRadius = 8,
				Cursor = "pointer",
				BackgroundColor3 = Color3.fromHex("#2f6fed"),
				OnClick = function()
					local nextTasks = table.clone(State.peek(tasks))
					table.insert(nextTasks, `Task {#nextTasks + 1}`)
					tasks:set(nextTasks)
				end,
				[Children] = { Text { Text = "Add a task", TextColor3 = Color3.fromHex("#ffffff") } },
			},
		},
	}
end)
```

Click the button a few times.

Have a closer look at what the click does. It does not add to the list that is already there. It makes a **copy**, adds to the copy and then sets it. This is how Clover knows that something changed. If you edit the old table and set it again, it is still the same table as far as anyone can tell.

## Cleaning Up
Every state object belongs to a `scope`. When the scope is destroyed, everything in it goes too. That is why `ForValues` hands you its own `scope`: each row gets one, and when a task is removed, whatever was created for that row is cleaned up with it. So inside `ForValues`, create your state with the `scope` you were given.

## Springs
Changes so far have been instant. A `Spring` is a state object that follows another one, but takes a moment to get there, the way a real object would.

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")

local Frame, Children = Elements.Frame, Elements.Children

return App.mount(function(scope, app)
	local hovered = scope:Value(false)

	local scale = scope:Spring(
		scope:Computed(function(use)
			return if use(hovered) then 1.15 else 1
		end),
		20,
		0.6
	)

	return Frame {
		Size = { "fill", "fill" },
		Layout = { AlignItems = "Center", JustifyContent = "Center" },
		[Children] = {
			Frame {
				Size = { 120, 120 },
				CornerRadius = 24,
				BackgroundColor3 = Color3.fromHex("#2f6fed"),
				Scale = scale,
				OnPointerEnter = function()
					hovered:set(true)
				end,
				OnPointerLeave = function()
					hovered:set(false)
				end,
			},
		},
	}
end)
```

Move your mouse over the square, then away again.

Notice how little we had to say. We never wrote “animate from 1 to 1.15”. We said what the scale **should be**, and the spring works out how to get there. Move your mouse away halfway through and it turns around gracefully, with no extra code.

The two numbers are:

- **speed**, how quickly it gets there; and
- **damping**, how much it bounces. `1` settles without overshooting, and lower numbers wobble more. Try `0.3` and see.

## Tweens
A `Tween` also follows a value, but over a fixed amount of time:

```luau
local fade = scope:Tween(goal, { Time = 0.3, Easing = "OutQuad" })
```

As a rule of thumb, reach for a `Spring` when something responds to a person, and for a `Tween` when you need it to take an exact amount of time.

Both can animate numbers and colours, among other things, so you can give either of them a `Computed` that returns a `Color3`.

> Some people find movement uncomfortable and turn on **Reduce Motion** in their system settings. Clover respects this and skips ahead to the final value, so you do not need to do anything.

## Next Step
Your code is probably starting to repeat itself. Let’s tidy it up in [Components](./components.md).
