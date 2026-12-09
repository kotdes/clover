local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")
local State = require("@clover/state/state")

local Frame = Elements.Frame
local Text = Elements.Text
local Children = Elements.Children
local OnEvent = Elements.OnEvent

Fonts.add("Allo", "../../../assets/fonts/Allo-Regular.otf")
Fonts.add("Allo Medium", "../../../assets/fonts/Allo-Medium.otf")

local Colors = {
	OnSurface = Color3.fromRGB(17, 17, 20),
	OnSurfaceVariant = Color3.fromRGB(122, 122, 130),
	SurfaceContainer = Color3.fromRGB(242, 242, 247),
	SurfaceBright = Color3.fromRGB(255, 255, 255),
	Tonal = Color3.fromRGB(232, 232, 237),
	Outline = Color3.fromRGB(209, 209, 214),
	Blue = Color3.fromRGB(10, 132, 255),
	Amber = Color3.fromRGB(255, 159, 10),
	Pink = Color3.fromRGB(255, 55, 95),
	Teal = Color3.fromRGB(48, 176, 199),
	Green = Color3.fromRGB(52, 199, 89),
	Indigo = Color3.fromRGB(94, 92, 230),
}

local navigation = {
	{ colour = Colors.Blue, label = "Inbox", count = "14" },
	{ colour = Colors.Amber, label = "Today", count = "6" },
	{ colour = Colors.Pink, label = "Upcoming" },
	{ colour = Colors.Teal, label = "Anytime", count = "3" },
	{ colour = Colors.Green, label = "Someday" },
	{ colour = Colors.Indigo, label = "Logbook" },
}

local tasks = {
	{ label = "Call the dentist", tag = "#calls" },
	{ label = "Reply to the landlord", tag = "#email" },
	{ label = "Book flights for March", tag = "#travel" },
}

local function label(text: string, size: number, colour, font: string?)
	return Text({ Text = text, TextSize = size, TextColor3 = colour, FontFace = font, TextWrapped = false })
end

return App.mount(function(scope)
	local goal = scope:Value(0.2)
	local progress = scope:Spring(goal, 20, 1)
	goal:set(0.8)

	local rows = {}
	for index, item in navigation do
		rows[index] = Frame({
			Size = { "100%", 32 },
			Padding = 8,
			CornerRadius = "concentric",
			BackgroundColor3 = if index == 1 then Colors.Tonal else nil,
			Layout = { Direction = "Row", Gap = 8, AlignItems = "Center" },
			[Children] = {
				Frame({ Size = { 16, 16 }, CornerRadius = 4, BackgroundColor3 = item.colour }),
				label(item.label, 14, Colors.OnSurface, if index == 1 then "Allo Medium" else nil),
				Frame({ Size = { "fill", 1 } }),
				if item.count then label(item.count, 13, Colors.OnSurfaceVariant) else Frame({ Size = { 0, 0 } }),
			},
		})
	end

	local content = {}
	for index, task in tasks do
		local done = scope:Value(false)
		content[index] = Frame({
			Size = { "100%", 48 },
			Padding = 16,
			CornerRadius = 12,
			BackgroundColor3 = Colors.SurfaceBright,
			Layout = { Direction = "Row", Gap = 12, AlignItems = "Center" },
			[OnEvent("Click")] = function()
				done:set(not State.peek(done))
			end,
			[Children] = {
				Frame({
					Size = { 16, 16 },
					CornerRadius = 4,
					BackgroundColor3 = scope:Computed(function(use)
						return if use(done) then Colors.Blue else nil
					end),
					Outline = { Color3 = Colors.Outline, Thickness = 1 },
				}),
				label(task.label, 14, Colors.OnSurface),
				Frame({ Size = { "fill", 1 } }),
				label(task.tag, 13, Colors.OnSurfaceVariant),
			},
		})
	end
	content[4] = Frame({
		Size = { "100%", 80 },
		Layout = { Type = "Grid", Columns = 2, AutoRows = 80, Gap = 8 },
		[Children] = {
			Frame({ CornerRadius = 12, BackgroundColor3 = Colors.SurfaceBright }),
			Frame({
				Padding = 16,
				CornerRadius = 12,
				BackgroundColor3 = Colors.SurfaceBright,
				[Children] = Frame({
					Size = {
						scope:Computed(function(use)
							return `{use(progress) * 100}%`
						end),
						8,
					},
					CornerRadius = 4,
					BackgroundColor3 = Colors.Blue,
				}),
			}),
		},
	})

	return Frame({
		Padding = 8,
		BackgroundColor3 = Colors.SurfaceContainer,
		Layout = { Direction = "Row", Gap = 12 },
		[Children] = {
			Frame({
				Size = { 160, "100%" },
				Padding = 8,
				CornerRadius = 20,
				BackgroundColor3 = Colors.SurfaceBright,
				Layout = { Direction = "Column", Gap = 4 },
				[Children] = rows,
			}),
			Frame({
				Size = { "fill", "100%" },
				Padding = 8,
				Layout = { Direction = "Column", Gap = 8 },
				[Children] = content,
			}),
		},
	})
end)
