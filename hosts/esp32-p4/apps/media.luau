local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Fonts = require("@clover/ui/fonts")
local Glyphs = require("@clover/ui/glyphs")

local Frame = Elements.Frame
local Glyph = Elements.Glyph
local ImageLabel = Elements.ImageLabel
local Children = Elements.Children

Fonts.add("Figtree", "../../../../pantheon-clover/assets/fonts/Figtree-Variable.ttf")
Glyphs.generator("ring", function(step: number)
	local length = math.max(step / 64 * 2 * math.pi * 40, 0.01)
	return string.format(
		'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="none" stroke="#fff" stroke-width="10" stroke-linecap="round" stroke-dasharray="%.2f 1000" transform="rotate(-90 50 50)"/></svg>',
		length
	)
end)

local Canvas = Color3.fromRGB(242, 242, 247)
local Bright = Color3.fromRGB(255, 255, 255)
local Blue = Color3.fromRGB(10, 132, 255)
local Pink = Color3.fromRGB(255, 55, 95)
local Dark = Color3.fromRGB(17, 17, 20)

local function card(children)
	return Frame({
		Size = { "100%", "auto" },
		Padding = 16,
		CornerRadius = 20,
		BackgroundColor3 = Bright,
		Layout = { Direction = "Row", Gap = 20, AlignItems = "Center" },
		[Children] = children,
	})
end

local function picture(path, fit, radius)
	return ImageLabel({
		Image = path,
		Size = { 96, 96 },
		ScaleType = fit,
		CornerRadius = radius,
		BackgroundColor3 = Canvas,
	})
end

return App.mount(function()
	return Frame({
		Padding = 24,
		BackgroundColor3 = Canvas,
		Layout = { Direction = "Column", Gap = 16 },
		[Children] = {
			card({
				Glyph({ Glyph = "star", GlyphSize = 24, TextColor3 = Blue }),
				Glyph({ Glyph = "house", GlyphSize = 32, TextColor3 = Pink }),
				Glyph({ Glyph = "settings", GlyphSize = 48, TextColor3 = Dark }),
				Glyph({ Glyph = "ring@40", GlyphSize = 48, TextColor3 = Blue }),
			}),
			card({
				picture("assets/images/gradient.png", "Fit", 0),
				picture("assets/images/gradient.jpg", "Stretch", 0),
				picture("assets/images/ring.png", "Fit", 24),
				picture("assets/images/checker.png", "Stretch", 60),
			}),
		},
	})
end)
