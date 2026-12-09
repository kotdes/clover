local Pantheon = require("@pantheon")
local Children = Pantheon.Children

return Pantheon.mount(function(scope, app, theme)
	local value = scope:Value(0.4)
	local on = scope:Value(true)
	local choice = scope:Value("b")
	return scope:Frame({
		Size = { "100%", "100%" },
		BackgroundColor3 = theme.Colors.Background,
		Padding = 16,
		Layout = { Direction = "Row", Gap = 16 },
		[Children] = {
			scope:Frame({
				Size = { "fill", "100%" },
				Layout = { Gap = 14 },
				[Children] = {
					scope:Frame({
						Layout = { Direction = "Row", Gap = 10, AlignItems = "Center" },
						[Children] = {
							scope:Chip({ Text = "Chip" }),
							scope:Chip({ Text = "Selected", Selected = true }),
							scope:Avatar({ Initials = "AB" }),
						},
					}),
					scope:Switch({ Checked = on, Label = "Switch" }),
					scope:Slider({ Value = value }),
					scope:Progress({ Value = 0.6 }),
					scope:Frame({
						Layout = { Direction = "Row", Gap = 20, AlignItems = "Center" },
						[Children] = {
							scope:Progress({ Variant = "Circular", Value = 0.65 }),
							scope:LoadingIndicator({}),
							scope:LoadingIndicator({ Kind = "Dots" }),
						},
					}),
					scope:Alert({ Tone = "Success", Title = "Saved", Text = "Your changes were saved." }),
				},
			}),
			scope:Frame({
				Size = { "fill", "100%" },
				Layout = { Gap = 14 },
				[Children] = {
					scope:Button({ Text = "Filled" }),
					scope:Button({ Text = "Tonal", Variant = "Tonal" }),
					scope:RadioGroup({
						Value = choice,
						Items = { { Value = "a", Label = "Alpha" }, { Value = "b", Label = "Beta" } },
					}),
					scope:Pagination({ PageCount = 5 }),
				},
			}),
		},
	})
end, { Fonts = "assets/fonts/Figtree-Variable.ttf" })
