local Events = {}

Events.Aliases = {
	PointerEnter = { "PointerEnter", "MouseEnter" },
	PointerLeave = { "PointerLeave", "MouseLeave" },
	PointerMove = { "PointerMove", "MouseMoved", "InputChanged" },
	PointerDown = { "PointerDown", "InputBegan" },
	PointerUp = { "PointerUp", "InputEnded" },
	PointerCancel = { "PointerCancel" },
	Click = { "Click", "Activated" },
	DoubleClick = { "DoubleClick" },
	ContextMenu = { "ContextMenu", "MouseButton2Click" },
	Scroll = { "Scroll", "InputChanged" },
	Pinch = { "Pinch" },
	Fling = { "Fling" },
	KeyDown = { "KeyDown", "InputBegan" },
	KeyUp = { "KeyUp", "InputEnded" },
	TextInput = { "TextInput" },
	Composition = { "Composition" },
	Focus = { "Focus", "Focused" },
	Blur = { "Blur", "FocusLost" },
}

Events.Bubbles = {
	PointerEnter = false,
	PointerLeave = false,
	Focus = false,
	Blur = false,
}

local known: { [string]: boolean } = {}

for _, names in Events.Aliases do
	for _, name in names do
		known[name] = true
	end
end

for button = 1, 3 do
	known[`MouseButton{button}Down`] = true
	known[`MouseButton{button}Up`] = true
end

function Events.isKnown(name: string): boolean
	return known[name] == true
end

function Events.names(): { string }
	local list = {}
	for name in known do
		table.insert(list, name)
	end
	table.sort(list)
	return list
end

function Events.namesFor(kind: string, button: number?): { string }
	local base = Events.Aliases[kind]
	if base == nil then
		return { kind }
	end
	if
		button
		and (kind == "PointerDown" or kind == "PointerUp")
		and button >= 1
		and button <= 3
	then
		local names = table.clone(base)
		table.insert(names, `MouseButton{button}{if kind == "PointerDown" then "Down" else "Up"}`)
		return names
	end
	return base
end

return Events
