--!nolint ForRange
local Color3 = require("../draw/color3")
local Events = require("./events")
local Nodes = require("../state/nodes")
local Images = require("./images")

local castToState = Nodes.castToState
local peek = Nodes.peek

local Children = setmetatable({}, {
	__tostring = function()
		return "Children"
	end,
})

local EventKeyMeta = {
	__tostring = function(self)
		return `OnEvent "{self.Name}"`
	end,
}

local eventKeys: { [string]: any } = {}

local function OnEvent(name: string): any
	local key = eventKeys[name]
	if key == nil then
		key = setmetatable({ Name = name }, EventKeyMeta)
		eventKeys[name] = key
	end
	return key
end

local OutKeyMeta = {
	__tostring = function(self)
		return `Out "{self.Name}"`
	end,
}

local outKeys: { [string]: any } = {}
local OUT_NAMES = { AbsolutePosition = true, AbsoluteSize = true, ContentSize = true }

local function Out(name: string): any
	local key = outKeys[name]
	if key == nil then
		key = setmetatable({ Name = name }, OutKeyMeta)
		outKeys[name] = key
	end
	return key
end

local function isOutKey(value: any): boolean
	return type(value) == "table" and getmetatable(value) == OutKeyMeta
end

local function isShorthandEvent(value: any): boolean
	return type(value) == "string"
		and #value > 2
		and string.sub(value, 1, 2) == "On"
		and Events.isKnown(string.sub(value, 3))
end

local function isEventKey(value: any): boolean
	return type(value) == "table" and getmetatable(value) == EventKeyMeta
end

local ElementMeta = {}
ElementMeta.__index = ElementMeta

function ElementMeta.__tostring(self)
	return `<{self.Class}>`
end

export type Element = {
	Class: string,
	Props: { [string]: any },
	Children: { any },
	Schema: { [string]: string },
	Handlers: { [string]: (any) -> () },
	Outs: { [string]: any },
	Dynamic: boolean,
}

local Elements = {}
Elements.Children = Children
Elements.OnEvent = OnEvent
Elements.Out = Out

local function isElement(value: any): boolean
	return type(value) == "table" and getmetatable(value) == ElementMeta
end

local function describe(value: any): string
	if type(value) == "table" then
		if Color3.is(value) then
			return "a Color3"
		end
		return "a table"
	end
	return `a {type(value)}`
end

local validators: { [string]: (any) -> boolean } = {
	colour = Color3.is,
	number = function(value)
		return type(value) == "number"
	end,
	boolean = function(value)
		return type(value) == "boolean"
	end,
	string = function(value)
		return type(value) == "string"
	end,
	table = function(value)
		return type(value) == "table"
	end,
	length = function(value)
		return type(value) == "number" or type(value) == "string"
	end,
	radius = function(value)
		return type(value) == "number" or type(value) == "table" or value == "concentric"
	end,
	box = function(value)
		return type(value) == "number" or type(value) == "table"
	end,
	key = function(value)
		return type(value) == "string" or type(value) == "number"
	end,
	anyvalue = function(value)
		return type(value) == "string" or type(value) == "number" or type(value) == "boolean"
	end,
}

local expectations: { [string]: string } = {
	colour = "a Color3",
	number = "a number",
	boolean = "a boolean",
	string = "a string",
	table = "a table",
	length = 'a number or a string such as "50%"',
	radius = 'a number, a table of four numbers, or "concentric"',
	box = "a number or a table of numbers",
	key = "a string or a number",
	anyvalue = "a string, a number or a boolean",
}

local box: { [string]: string } = {
	Size = "table",
	MinSize = "table",
	MaxSize = "table",
	AspectRatio = "number",
	Padding = "box",
	Margin = "box",
	Layout = "table",
	Flex = "table",
	Absolute = "boolean",
	Position = "table",
	BackgroundColor3 = "colour",
	BackgroundTransparency = "number",
	CornerRadius = "radius",
	CornerSmoothing = "number",
	Outline = "table",
	Shadow = "table",
	ClipsDescendants = "boolean",
	Visible = "boolean",
	Cursor = "string",
	DragRegion = "boolean",
	Focusable = "boolean",
	PointerEvents = "string",
	TextInput = "boolean",
	ScrollOffset = "table",
	Rotation = "number",
	Scale = "box",
	TransformOrigin = "table",
	GroupTransparency = "number",
	Gradient = "table",
	Offset = "table",
	BackdropBlur = "number",
	BackdropBlurRamp = "number",
	Layer = "boolean",
	ZIndex = "number",
	GridColumn = "box",
	GridRow = "box",
	Key = "key",
	Role = "string",
	AccessibleLabel = "string",
	AccessibleDescription = "string",
	AccessibleValue = "anyvalue",
	AccessibleState = "table",
	AccessibleLive = "string",
	AccessibleHidden = "boolean",
	HeadingLevel = "number",
	TabIndex = "number",
}

local function distance(a: string, b: string): number
	local previous = {}
	for column = 0, #b do
		previous[column] = column
	end
	for row = 1, #a do
		local current = { [0] = row }
		for column = 1, #b do
			local cost = if string.sub(a, row, row) == string.sub(b, column, column) then 0 else 1
			current[column] =
				math.min(previous[column] + 1, current[column - 1] + 1, previous[column - 1] + cost)
		end
		previous = current
	end
	return previous[#b]
end

local function suggest(schema: { [string]: string }, key: string): string?
	local best, bestDistance = nil, 3
	for candidate in schema do
		local gap = distance(string.lower(key), string.lower(candidate))
		if gap < bestDistance then
			best, bestDistance = candidate, gap
		end
	end
	return best
end

local function containsState(value: any): boolean
	if castToState(value) then
		return true
	end
	if type(value) == "table" and getmetatable(value) == nil then
		for _, inner in value do
			if containsState(inner) then
				return true
			end
		end
	end
	return false
end

local function snapshot(value: any): any
	local state = castToState(value)
	if state then
		value = peek(state)
	end
	if type(value) == "table" and getmetatable(value) == nil then
		local copy = {}
		for key, inner in value do
			copy[key] = snapshot(inner)
		end
		return copy
	end
	return value
end

Elements.snapshot = snapshot

local function checkList(
	class: string,
	value: { any },
	fail: (string, number?) -> (),
	depth: number
)
	local count = 0
	for _ in value do
		count += 1
	end
	if count ~= #value then
		fail(
			`{class}: a list of children must be an array in order (keys 1 to n). A table with other keys has no defined order. With ForPairs, return numbers as the keys`,
			depth
		)
	end
end

local function collect(
	class: string,
	into: { any },
	value: any,
	fail: (string, number?) -> (),
	depth: number,
	allowState: boolean
)
	if value == nil or value == false then
		return
	end
	if isElement(value) then
		table.insert(into, value)
		return
	end
	if castToState(value) then
		if allowState then
			table.insert(into, value)
			return
		end
		collect(class, into, peek(value), fail, depth, false)
		return
	end
	if type(value) ~= "table" then
		fail(`{class}: a child must be an element, not {describe(value)}`, depth)
	end
	if next(value) ~= nil and value[1] == nil then
		for _, inner in value do
			if isElement(inner) or castToState(inner) then
				checkList(class, value, fail, depth)
			end
		end
		fail(
			`{class}: a child is a table, not an element. Did you forget to call Frame or Text?`,
			depth
		)
	end
	checkList(class, value, fail, depth)
	for index = 1, #value do
		collect(class, into, value[index], fail, depth + 1, allowState)
	end
end

local function define(class: string, extra: { [string]: string }): ({ [any]: any }?) -> Element
	local schema: { [string]: string } = table.clone(box)
	for key, kind in extra do
		schema[key] = kind
	end

	local function fail(message: string, depth: number?)
		error(message, 3 + (depth or 0))
	end

	return function(props)
		local fields = {}
		local children: { any } = {}
		local handlers: { [string]: (any) -> () } = {}
		local outs: { [string]: any } = {}
		local dynamic = false
		for key, value in props or {} do
			if key == Children then
				collect(class, children, value, fail, 1, true)
			elseif isEventKey(key) or isShorthandEvent(key) then
				if type(key) == "string" then
					key = { Name = string.sub(key, 3) }
				end
				if not Events.isKnown(key.Name) then
					local hint = nil
					local best = 3
					for _, candidate in Events.names() do
						local gap = distance(string.lower(key.Name), string.lower(candidate))
						if gap < best then
							hint, best = candidate, gap
						end
					end
					fail(
						`{class}: unknown event "{key.Name}"{if hint
							then `. Did you mean "{hint}"?`
							else ""}`
					)
				end
				if castToState(value) then
					fail(
						`{class}: the handler for "{key.Name}" must be a function, not a state object`
					)
				end
				if value ~= nil and type(value) ~= "function" then
					fail(
						`{class}: the handler for "{key.Name}" must be a function, not {describe(
							value
						)}`
					)
				end
				handlers[key.Name] = value
			elseif isOutKey(key) then
				if not OUT_NAMES[key.Name] then
					fail(
						`{class}: unknown Out "{key.Name}". Use AbsolutePosition, AbsoluteSize or ContentSize`
					)
				end
				if not castToState(value) or type(value) ~= "table" or value.set == nil then
					fail(`{class}: Out "{key.Name}" needs a Value state to write into`)
				end
				outs[key.Name] = value
			elseif type(key) ~= "string" then
				fail(`{class}: children go in [Children], not in the array part of the table`)
			else
				local kind = schema[key]
				if kind == nil then
					local hint = suggest(schema, key)
					fail(
						`{class}: unknown property "{key}"{if hint
							then `. Did you mean "{hint}"?`
							else ""}`
					)
				end
				local current = peek(value)
				if current ~= nil and not validators[kind](current) then
					fail(`{class}.{key} expects {expectations[kind]}, got {describe(current)}`)
				end
				if containsState(value) then
					dynamic = true
				end
				fields[key] = value
			end
		end
		for _, child in children do
			if castToState(child) then
				dynamic = true
			end
		end
		return setmetatable({
			Class = class,
			Props = fields,
			Children = children,
			Schema = schema,
			Handlers = handlers,
			Outs = outs,
			Dynamic = dynamic,
		}, ElementMeta) :: any
	end
end

Elements.Frame = define("Frame", {})

local defineGlyph = define("Glyph", {
	Glyph = "string",
	GlyphSize = "number",
	TextColor3 = "colour",
	TextTransparency = "number",
})

function Elements.Glyph(props: { [any]: any }?)
	local fields = table.clone(props or {})
	if fields.Size == nil then
		local size = fields.GlyphSize
		if size == nil then
			size = 20
		end
		fields.Size = { size, size }
	end
	return defineGlyph(fields)
end

local defineImage = define("ImageLabel", {
	Image = "table",
	ScaleType = "string",
	ImageColor3 = "colour",
	ImageTransparency = "number",
	ImageMask = "boolean",
	Sampling = "string",
})

function Elements.ImageLabel(props: { [any]: any }?)
	local fields = table.clone(props or {})
	local image = fields.Image
	if type(image) == "string" then
		image = Images.load(image)
		fields.Image = image
	end
	if
		fields.Size == nil
		and type(image) == "table"
		and castToState(image) == nil
		and image.Width ~= nil
	then
		fields.Size = { image.Width, image.Height }
	end
	return defineImage(fields)
end

Elements.Text = define("Text", {
	Text = "string",
	TextSize = "number",
	TextColor3 = "colour",
	TextTransparency = "number",
	FontFace = "string",
	FontWeight = "number",
	TextDirection = "string",
	TextXAlignment = "string",
	TextYAlignment = "string",
	TextWrapped = "boolean",
	LineHeight = "number",
	TextLanguage = "string",
	MaxLines = "number",
	TextTruncate = "string",
})

local function resolveFail(message: string)
	error(message, 0)
end

function Elements.resolveTracked(
	element: Element
): ({ [string]: any }, { Element }, { [any]: boolean }?)
	if not element.Dynamic then
		local props, list = Elements.resolve(element)
		return props, list, nil
	end
	local previous = Nodes.tracker
	local deps: { [any]: boolean } = {}
	Nodes.tracker = deps
	local ok, props, list = pcall(Elements.resolve, element)
	Nodes.tracker = previous
	if not ok then
		error(props, 0)
	end
	return props, list, deps
end

function Elements.resolve(element: Element): ({ [string]: any }, { Element })
	if not element.Dynamic then
		local list = {}
		for _, child in element.Children do
			table.insert(list, child)
		end
		return element.Props, list
	end

	local props = {}
	for key, value in element.Props do
		local resolved = snapshot(value)
		if castToState(value) and resolved ~= nil then
			local kind = element.Schema[key]
			if not validators[kind](resolved) then
				resolveFail(
					`{element.Class}.{key} expects {expectations[kind]}, but the state it was given now holds {describe(
						resolved
					)}`
				)
			end
		end
		props[key] = resolved
	end

	local list = {}
	for _, child in element.Children do
		if castToState(child) then
			collect(element.Class, list, peek(child), resolveFail, 0, false)
		else
			table.insert(list, child)
		end
	end
	return props, list
end

Elements.is = isElement

return Elements
