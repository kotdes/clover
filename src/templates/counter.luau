local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")
local State = require("@clover/state/state")

local Frame, Text, Children = Elements.Frame, Elements.Text, Elements.Children

local SYSTEM_FONTS = { macos = "Helvetica Neue", windows = "Segoe UI", linux = "Noto Sans" }

Fonts.add("System", { Family = SYSTEM_FONTS[Clover.system.Platform] })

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
