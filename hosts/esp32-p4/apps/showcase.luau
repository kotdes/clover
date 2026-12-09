local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")
local State = require("@clover/state/state")

local Frame = Elements.Frame
local Text = Elements.Text
local Children = Elements.Children
local OnEvent = Elements.OnEvent

Fonts.add("Figtree", "../../../../pantheon-clover/assets/fonts/Figtree-Variable.ttf")

local Colors = {
	SurfaceContainer = Color3.fromRGB(242, 242, 247),
	SurfaceBright = Color3.fromRGB(255, 255, 255),
	OnPrimary = Color3.fromRGB(255, 255, 255),
}

local cards = {
	{ label = "Sunrise", from = "#F5C518", to = "#F0436E", angle = 45 },
	{ label = "Lagoon", from = "#3FB8AF", to = "#3B9BF0", angle = 90 },
	{ label = "Dusk", from = "#5E5CE6", to = "#FF375F", angle = 0 },
}

local knobs = {
	{ from = "#3B9BF0", to = "#5E5CE6", stiffness = 420, damping = 14 },
	{ from = "#F5C518", to = "#F0436E", stiffness = 160, damping = 9 },
	{ from = "#3FB8AF", to = "#34C759", stiffness = 60, damping = 5 },
}

local TRAVEL = 413

return App.mount(function(scope, app)
	local goal = scope:Value(0)
	app.every(2.4, function()
		goal:set(1 - State.peek(goal))
	end)

	local cardFrames = {}
	for index, card in cards do
		cardFrames[index] = Frame({
			Padding = 16,
			CornerRadius = 20,
			BackgroundColor3 = Color3.fromHex(card.from),
			Gradient = { Color3 = Color3.fromHex(card.to), Angle = card.angle },
			[Children] = Text({
				Text = card.label,
				TextSize = 18,
				TextColor3 = Colors.OnPrimary,
				FontFace = "Figtree",
				TextWrapped = false,
			}),
		})
	end

	local knobFrames = {}
	for index, knob in knobs do
		local position = scope:Spring(goal, knob.stiffness, knob.damping)
		knobFrames[index] = Frame({
			Size = { 36, 36 },
			CornerRadius = 18,
			BackgroundColor3 = Color3.fromHex(knob.from),
			Gradient = { Color3 = Color3.fromHex(knob.to), Angle = 45 },
			Rotation = scope:Computed(function(use)
				return use(position) * 360
			end),
			Margin = {
				0,
				0,
				0,
				scope:Computed(function(use)
					return use(position) * TRAVEL
				end),
			},
		})
	end

	return Frame({
		Padding = 12,
		BackgroundColor3 = Colors.SurfaceContainer,
		Layout = { Direction = "Column", Gap = 12 },
		[Children] = {
			Frame({
				Size = { "100%", 112 },
				Layout = { Type = "Grid", Columns = 3, AutoRows = 112, Gap = 12 },
				[Children] = cardFrames,
			}),
			Frame({
				Size = { "100%", "fill" },
				Padding = 20,
				CornerRadius = 20,
				BackgroundColor3 = Colors.SurfaceBright,
				Layout = { Direction = "Column", Gap = 8 },
				[OnEvent("Click")] = function()
					goal:set(1 - State.peek(goal))
				end,
				[Children] = knobFrames,
			}),
		},
	})
end)
