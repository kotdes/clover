local Color3 = require("../draw/color3")
local Elements = require("./elements")
local YogaLayout = require("../layout/yogalayout")
local Profile = require("./profile")
local Graph = require("../state/graph")
local State = require("../state/state")
local Glyphs = require("./glyphs")
local Images = require("./images")
local Text = require("./text")

local JUSTIFY = {
	Start = 0,
	Center = 1,
	End = 2,
	SpaceBetween = 3,
	SpaceAround = 4,
	SpaceEvenly = 5,
}

local ALIGN_ITEMS = { Stretch = 0, Start = 1, Center = 2, End = 3 }
local ALIGN_SELF = { Auto = 0, Start = 1, Center = 2, End = 3, Stretch = 4 }

export type Spec = { [any]: any }

export type Item = {
	deps: { [any]: boolean }?,
	childElements: { any }?,
	stamp: number?,
	lastY: number?,
	lastChange: number?,
	subtreeDeps: { any }?,
	subtreeStamp: number?,
	shapeFrame: number?,
	reuse: Reuse?,
	style: Text.Style?,
	class: string,
	spec: Spec,
	node: number,
	children: { Item },
	isRow: boolean,
	appliedGap: number,
	element: any,
	parent: Item?,
	key: (string | number)?,
	bounds: { X: number, Y: number, Width: number, Height: number }?,
}

type Reuse = {
	segment: any,
	frame: number,
	x: number,
	y: number,
	width: number,
	height: number,
	scale: number,
	opacity: number,
	area: { number }?,
	layerDepth: number,
	dragDepth: number,
	windowWidth: number,
	windowHeight: number,
	parent: { number }?,
	hits: { Hit },
	drags: { { number } },
	excludes: { { number } },
}

export type Hit = {
	Matrix: { number }?,
	Item: Item,
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Radii: { number },
	Clip: { number }?,
	Target: boolean,
}

type Box = {
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Radii: { number },
	Smoothing: number,
}

local function create(requested: string?)
	local kind = requested or (Clover and Clover.layoutEngine)
	local Scene = {}

	Scene.hits = {} :: { Hit }
	Scene.hitCount = 0
	Scene.dragRegions = {} :: { { number } }
	Scene.dragExcludes = {} :: { { number } }
	Scene.motion = false
	Scene.reuse = false
	Scene.replayed = 0
	Scene.hooks = { discard = nil :: ((Item) -> ())? }

	local currentScale = 1
	local frame = 0
	local capturing = false
	local unsafe = false
	local dragDepth = 0
	local layerDepth = 0
	local windowBounds = { 0, 0, 0, 0 }
	local layout: any = nil
	local layoutOut: buffer = buffer.create(0)
	local bySlot: { [number]: Item } = {}

	local function measure(
		slot: number,
		width: number,
		widthMode: number,
		_height: number,
		_heightMode: number
	)
		local item = bySlot[slot]
		if item == nil then
			return 0, 0
		end
		local maxWidth = if widthMode == 0 then nil else width
		local contentWidth, contentHeight = Text.measure(item.style :: Text.Style, maxWidth)
		local resultWidth = if widthMode == 1 then width else contentWidth
		return math.ceil(resultWidth * currentScale) / currentScale,
			math.ceil(contentHeight * currentScale) / currentScale
	end

	local function box4(value: number | { number }): (number, number, number, number)
		if type(value) == "number" then
			return value, value, value, value
		elseif #value == 2 then
			return value[1], value[2], value[1], value[2]
		end
		return value[1], value[2], value[3], value[4]
	end

	local function endMargin(value: (number | { number })?, isRow: boolean): number
		if value == nil then
			return 0
		end
		if type(value) == "number" then
			return value
		end
		if #value == 2 then
			return if isRow then value[2] else value[1]
		end
		return if isRow then value[2] else value[3]
	end

	local NAN = 0 / 0

	local function sameValue(a: any, b: any): boolean
		if a == b then
			return true
		end
		if type(a) ~= "table" or type(b) ~= "table" then
			return false
		end
		if getmetatable(a) ~= nil or getmetatable(b) ~= nil then
			return false
		end
		for key, value in a do
			if not sameValue(value, b[key]) then
				return false
			end
		end
		for key in b do
			if a[key] == nil then
				return false
			end
		end
		return true
	end

	local styleBuffer = buffer.create(128)

	local function put(index: number, value: number)
		buffer.writef32(styleBuffer, index * 4, value)
	end

	local function putLength(index: number, value: any)
		if type(value) == "number" then
			put(index, 1)
			put(index + 1, value)
		elseif type(value) == "string" then
			put(index, 2)
			put(index + 1, (tonumber(string.sub(value, 1, #value - 1)) or 0) / 100)
		else
			put(index, 0)
			put(index + 1, 0)
		end
	end

	local function putSize(
		index: number,
		value: any,
		parentIsRow: boolean,
		isWidth: boolean
	): boolean
		local fillsMainAxis = false
		if value == "fill" then
			if parentIsRow == isWidth then
				fillsMainAxis = true
				value = nil
			else
				value = "100%"
			end
		end
		if value == "auto" then
			value = nil
		end
		putLength(index, value)
		return fillsMainAxis
	end

	local function apply(item: Item, previous: Spec?, spec: Spec, parentIsRow: boolean)
		local slot = item.node
		local layoutSpec = spec.Layout or {}

		put(0, if layoutSpec.Direction == "Row" then 1 else 0)
		put(1, ALIGN_ITEMS[layoutSpec.AlignItems or "Stretch"] or 0)
		put(2, JUSTIFY[layoutSpec.JustifyContent or "Start"] or 0)
		put(3, if layoutSpec.Wrap then 1 else 0)

		local size = spec.Size
		local fillsWidth = putSize(7, size and size[1], parentIsRow, true)
		local fillsHeight = putSize(9, size and size[2], parentIsRow, false)
		local grow, shrink, basis: number | string = 0, 0, "auto"
		if fillsWidth or fillsHeight then
			grow, shrink, basis = 1, 1, 0
		end
		local flex = spec.Flex
		if flex then
			grow = flex.Grow or grow
			shrink = flex.Shrink or shrink
			basis = flex.Basis or basis
		end
		put(4, ALIGN_SELF[flex and flex.AlignSelf or "Auto"] or 0)
		put(11, grow)
		put(12, shrink)
		putLength(13, if basis == "auto" then nil else basis)

		local minSize, maxSize = spec.MinSize, spec.MaxSize
		putLength(15, minSize and minSize[1])
		putLength(17, minSize and minSize[2])
		putLength(19, maxSize and maxSize[1])
		putLength(21, maxSize and maxSize[2])
		put(23, spec.AspectRatio or NAN)

		local top, right, bottom, left = 0, 0, 0, 0
		if spec.Padding then
			top, right, bottom, left = box4(spec.Padding)
		end
		put(24, top)
		put(25, right)
		put(26, bottom)
		put(27, left)

		local position = spec.Position or {}
		local absolute = spec.Absolute == true
		put(5, if absolute then 1 else 0)
		put(28, if absolute then position.Left or NAN else NAN)
		put(29, if absolute then position.Top or NAN else NAN)
		put(30, if absolute then position.Right or NAN else NAN)
		put(31, if absolute then position.Bottom or NAN else NAN)
		put(6, if spec.Visible == false then 1 else 0)
		layout:style(slot, styleBuffer)

		local grid = layoutSpec.Type == "Grid"
		local wasGrid = previous ~= nil and (previous.Layout or {}).Type == "Grid"
		if grid or wasGrid then
			if layout.grid == nil then
				error("grid layout needs the native layout engine", 0)
			end
			if grid then
				local gap = layoutSpec.Gap or 0
				local columnGap, rowGap = gap, gap
				if type(gap) == "table" then
					columnGap, rowGap = gap[1] or 0, gap[2] or 0
				end
				layout:grid(
					slot,
					layoutSpec.Columns or 1,
					layoutSpec.Rows,
					layoutSpec.AutoRows,
					columnGap,
					rowGap
				)
			else
				layout:flex(slot)
			end
		end
		local column, row = spec.GridColumn, spec.GridRow
		local placed = previous ~= nil and (previous.GridColumn ~= nil or previous.GridRow ~= nil)
		if (column ~= nil or row ~= nil or placed) and layout.place then
			local columnStart, columnSpan = column, 1
			if type(column) == "table" then
				columnStart, columnSpan = column[1], column[2] or 1
			end
			local rowStart, rowSpan = row, 1
			if type(row) == "table" then
				rowStart, rowSpan = row[1], row[2] or 1
			end
			layout:place(slot, columnStart or 0, columnSpan, rowStart or 0, rowSpan)
		end

		if previous == nil or not sameValue(previous.Margin, spec.Margin) then
			if spec.Margin or previous ~= nil then
				if spec.Margin then
					layout:margins(slot, box4(spec.Margin))
				else
					layout:margins(slot, 0, 0, 0, 0)
				end
			end
			item.appliedGap = 0
		end
	end

	local function notify(item: Item)
		bySlot[item.node] = nil
		local hook = Scene.hooks.discard
		if hook then
			hook(item)
		end
		for _, child in item.children do
			notify(child)
		end
	end

	local function discard(item: Item)
		notify(item)
		layout:free(item.node)
	end

	local function depsClean(item: Item): boolean
		local deps = item.deps
		if deps == nil then
			return true
		end
		local stamp = item.stamp
		for node in deps do
			Graph.evaluate(node, false)
			if (node.lastChange :: number) > stamp then
				return false
			end
		end
		return true
	end

	local function applyGaps(item: Item, isRow: boolean)
		local children = item.children
		local flow = item.spec.Layout or {}
		-- A grid has real gaps. A flex box gets them as margins, which the Yoga port also understands.
		local gap = if flow.Type == "Grid" then 0 else flow.Gap or 0
		local edge = if isRow then 1 else 2
		local lastFlow = 0
		for index, child in children do
			if not child.spec.Absolute then
				lastFlow = index
			end
		end
		for index, child in children do
			local wanted = if not child.spec.Absolute and index < lastFlow then gap else 0
			if wanted ~= child.appliedGap then
				layout:margin(child.node, edge, wanted + endMargin(child.spec.Margin, isRow))
				child.appliedGap = wanted
			end
		end
	end

	local reconcile

	local function sameDeps(a: { [any]: boolean }?, b: { [any]: boolean }?): boolean
		if a == nil or b == nil then
			return a == b
		end
		local count = 0
		for node in a do
			if not b[node] then
				return false
			end
			count += 1
		end
		for _ in b do
			count -= 1
		end
		return count == 0
	end

	-- Everything the item and its descendants read. While none of it has changed, nothing below needs a visit.
	local function finishSubtree(item: Item, started: number, membershipChanged: boolean)
		item.subtreeStamp = started
		local rebuild = membershipChanged or item.subtreeDeps == nil
		if not rebuild then
			for _, child in item.children do
				if child.shapeFrame == frame then
					rebuild = true
					break
				end
			end
		end
		if rebuild then
			item.shapeFrame = frame
			local list = {}
			if item.deps then
				for node in item.deps do
					list[#list + 1] = node
				end
			end
			for _, child in item.children do
				local below = child.subtreeDeps :: { any }
				table.move(below, 1, #below, #list + 1, list)
			end
			item.subtreeDeps = list
		end
	end

	local function subtreeClean(item: Item): boolean
		local stamp = item.subtreeStamp :: number
		local list = item.subtreeDeps :: { any }
		for index, node in list do
			Graph.evaluate(node, false)
			if (node.lastChange :: number) > stamp then
				-- Whatever changed once tends to change again, so it is looked at first next time.
				list[index], list[1] = list[1], node
				return false
			end
		end
		return true
	end

	-- An unchanged element has the same child list as last time, so each child can take its previous item directly.
	local function fastChildren(
		item: Item,
		childElements: { Elements.Element },
		isRow: boolean,
		started: number
	): boolean
		local children = item.children
		if #children ~= #childElements then
			return false
		end
		for index, child in children do
			local childElement = childElements[index]
			local props = childElement.Props
			local keyed = if props then props.Key else nil
			local wanted = if keyed ~= nil then State.peek(keyed) else nil
			if child.element ~= childElement or child.key ~= wanted then
				return false
			end
		end
		local respecced = false
		local latest = item.lastChange :: number
		for index, child in children do
			local spec = child.spec
			reconcile(child, childElements[index], isRow)
			if child.spec ~= spec then
				respecced = true
			end
			if (child.lastChange :: number) > latest then
				latest = child.lastChange :: number
			end
		end
		item.lastChange = latest
		if respecced then
			applyGaps(item, isRow)
		end
		finishSubtree(item, started, false)
		return true
	end

	function reconcile(previous: Item?, element: Elements.Element, parentIsRow: boolean): Item
		if
			previous ~= nil
			and previous.subtreeDeps ~= nil
			and previous.element == element
			and previous.class == element.Class
			and previous.childElements ~= nil
			and subtreeClean(previous)
		then
			return previous
		end
		local started = Graph.stamp()
		local unchanged = previous ~= nil
			and previous.element == element
			and previous.class == element.Class
			and previous.childElements ~= nil
			and depsClean(previous)
		if unchanged then
			local kept = previous :: Item
			if fastChildren(kept, kept.childElements :: { Elements.Element }, kept.isRow, started) then
				return kept
			end
		end
		local spec, childElements, deps
		if unchanged then
			spec, childElements = (previous :: Item).spec, (previous :: Item).childElements
		else
			spec, childElements, deps = Elements.resolveTracked(element)
		end
		local layoutSpec = spec.Layout
		local isRow = layoutSpec ~= nil and layoutSpec.Direction == "Row"
		local reusable = previous ~= nil and previous.class == element.Class
		local item: Item
		local previousSpec: Spec? = nil
		if reusable then
			item = previous :: Item
			previousSpec = item.spec
			item.spec = spec
		else
			item = {
				class = element.Class,
				spec = spec,
				node = layout:create(element.Class == "Text"),
				children = {},
				isRow = isRow,
				appliedGap = 0,
			}
		end
		local flipped = reusable and item.isRow ~= isRow
		item.isRow = isRow
		item.element = element
		item.key = spec.Key

		local depsChanged = false
		if not unchanged then
			depsChanged = not sameDeps(item.deps, deps)
			item.lastChange = frame
			item.deps = deps
			item.childElements = childElements
			item.stamp = Graph.stamp()
			apply(item, previousSpec, spec, parentIsRow)
		end

		if element.Class == "Text" and not unchanged then
			local style = Text.style(spec)
			if item.style == nil then
				item.style = style
				bySlot[item.node] = item
			elseif not sameValue(item.style, style) then
				item.style = style
				layout:dirty(item.node)
			end
		end

		local node = item.node
		local previousChildren = if flipped then {} else item.children
		if flipped then
			for _, child in item.children do
				layout:detach(node, child.node)
				discard(child)
			end
		end
		local children: { Item } = {}
		local byKey: { [string | number]: Item }? = nil
		for _, old in previousChildren do
			if old.key ~= nil then
				if byKey == nil then
					byKey = {}
				end
				(byKey :: { [string | number]: Item })[old.key] = old
			end
		end
		local reused: { [Item]: boolean } = {}
		for index, childElement in childElements do
			local wantedKey = if childElement.Props then State.peek(childElement.Props.Key) else nil
			local before: Item? = nil
			if wantedKey ~= nil and byKey ~= nil then
				local candidate = byKey[wantedKey]
				if candidate ~= nil and not reused[candidate] and candidate.class == childElement.Class then
					before = candidate
					reused[candidate] = true
				end
			elseif wantedKey == nil then
				local candidate = previousChildren[index]
				if
					candidate ~= nil
					and candidate.key == nil
					and not reused[candidate]
					and candidate.class == childElement.Class
				then
					before = candidate
					reused[candidate] = true
				end
			end
			children[index] = reconcile(before, childElement, isRow)
		end
		local listChanged = #children ~= #previousChildren
		if not listChanged then
			for index, child in children do
				if child ~= previousChildren[index] then
					listChanged = true
					break
				end
			end
		end
		if listChanged then
			item.lastChange = frame
			for _, old in previousChildren do
				layout:detach(node, old.node)
				if not reused[old] then
					discard(old)
				end
			end
			for index, child in children do
				layout:insert(node, child.node, index)
			end
		end
		item.children = children
		local latest = item.lastChange :: number
		for _, child in children do
			child.parent = item
			if (child.lastChange :: number) > latest then
				latest = child.lastChange :: number
			end
		end
		item.lastChange = latest

		applyGaps(item, isRow)
		finishSubtree(item, started, depsChanged or listChanged or flipped)
		return item
	end

	local ZERO_RADII = { 0, 0, 0, 0 }

	local function clampRadii(radii: { number }, width: number, height: number): { number }
		local tl, tr, br, bl = radii[1], radii[2], radii[3], radii[4]
		if tl == 0 and tr == 0 and br == 0 and bl == 0 then
			return ZERO_RADII
		end
		local factor = 1
		if tl + tr > width and tl + tr > 0 then
			factor = math.min(factor, width / (tl + tr))
		end
		if bl + br > width and bl + br > 0 then
			factor = math.min(factor, width / (bl + br))
		end
		if tl + bl > height and tl + bl > 0 then
			factor = math.min(factor, height / (tl + bl))
		end
		if tr + br > height and tr + br > 0 then
			factor = math.min(factor, height / (tr + br))
		end
		if factor == 1 then
			return radii
		end
		return { tl * factor, tr * factor, br * factor, bl * factor }
	end

	local function resolveCorners(
		spec: Spec,
		x: number,
		y: number,
		width: number,
		height: number,
		parent: Box?
	)
		local value = spec.CornerRadius
		local smoothing = spec.CornerSmoothing
		if value == nil or value == 0 then
			return ZERO_RADII, smoothing or 0
		end
		local radii = ZERO_RADII
		if value == "concentric" then
			if parent then
				local right = (parent.X + parent.Width) - (x + width)
				local bottom = (parent.Y + parent.Height) - (y + height)
				local left = x - parent.X
				local top = y - parent.Y
				radii = {
					math.max(0, parent.Radii[1] - math.min(left, top)),
					math.max(0, parent.Radii[2] - math.min(right, top)),
					math.max(0, parent.Radii[3] - math.min(right, bottom)),
					math.max(0, parent.Radii[4] - math.min(left, bottom)),
				}
				smoothing = smoothing or parent.Smoothing
			end
		elseif type(value) == "number" then
			radii = { value, value, value, value }
		elseif type(value) == "table" then
			radii = { value[1] or 0, value[2] or 0, value[3] or 0, value[4] or 0 }
		end
		return clampRadii(radii, width, height), smoothing or 0
	end

	local function multiply(parent: { number }?, own: { number }): { number }
		if parent == nil then
			return own
		end
		return {
			parent[1] * own[1] + parent[3] * own[2],
			parent[2] * own[1] + parent[4] * own[2],
			parent[1] * own[3] + parent[3] * own[4],
			parent[2] * own[3] + parent[4] * own[4],
			parent[1] * own[5] + parent[3] * own[6] + parent[5],
			parent[2] * own[5] + parent[4] * own[6] + parent[6],
		}
	end

	local function ownMatrix(spec: Spec, x: number, y: number, width: number, height: number)
		local rotation = spec.Rotation or 0
		local factor = spec.Scale
		local sx, sy = 1, 1
		if type(factor) == "number" then
			sx, sy = factor, factor
		elseif type(factor) == "table" then
			sx, sy = factor.X or factor[1] or 1, factor.Y or factor[2] or 1
		end
		local shift = spec.Offset
		local dx = if shift then (shift.X or shift[1] or 0) else 0
		local dy = if shift then (shift.Y or shift[2] or 0) else 0
		if rotation == 0 and sx == 1 and sy == 1 then
			if dx == 0 and dy == 0 then
				return nil
			end
			return { 1, 0, 0, 1, dx, dy }
		end
		local origin = spec.TransformOrigin
		local ox = x + width * (if origin then (origin.X or origin[1] or 0.5) else 0.5)
		local oy = y + height * (if origin then (origin.Y or origin[2] or 0.5) else 0.5)
		local radians = math.rad(rotation)
		local cos, sin = math.cos(radians), math.sin(radians)
		local a, b, c, d = cos * sx, sin * sx, -sin * sy, cos * sy
		return { a, b, c, d, ox - (a * ox + c * oy) + dx, oy - (b * ox + d * oy) + dy }
	end

	local BLACK = Color3.new(0, 0, 0)
	local WHITE = Color3.new(1, 1, 1)
	local IMAGE_FIT = { Stretch = 0, Fit = 1, Crop = 2, None = 3 }
	local rectProps = {}
	local shadowProps = {}

	local function fade(transparency: number?, opacity: number): number
		return 1 - (1 - (transparency or 0)) * opacity
	end

	local function boundsOf(matrix: { number }, x: number, y: number, width: number, height: number)
		local minX, minY, maxX, maxY = math.huge, math.huge, -math.huge, -math.huge
		for _, corner in
			{ { x, y }, { x + width, y }, { x, y + height }, { x + width, y + height } }
		do
			local px = matrix[1] * corner[1] + matrix[3] * corner[2] + matrix[5]
			local py = matrix[2] * corner[1] + matrix[4] * corner[2] + matrix[6]
			minX, minY = math.min(minX, px), math.min(minY, py)
			maxX, maxY = math.max(maxX, px), math.max(maxY, py)
		end
		return minX, minY, maxX - minX, maxY - minY
	end

	local function sameArea(a: { number }?, b: { number }?): boolean
		if a == nil or b == nil then
			return a == b
		end
		return a[1] == b[1] and a[2] == b[2] and a[3] == b[3] and a[4] == b[4]
	end

	local function sameParent(saved: { number }?, parent: Box?): boolean
		if parent == nil or saved == nil then
			return parent == nil and saved == nil
		end
		local radii = parent.Radii
		return saved[1] == parent.X
			and saved[2] == parent.Y
			and saved[3] == parent.Width
			and saved[4] == parent.Height
			and saved[5] == parent.Smoothing
			and saved[6] == radii[1]
			and saved[7] == radii[2]
			and saved[8] == radii[3]
			and saved[9] == radii[4]
	end

	local function replay(saved: Reuse, list: any, clip: number?)
		list:replay(saved.segment, clip)
		Scene.replayed += 1
		local hits = Scene.hits
		local count = Scene.hitCount
		for _, source in saved.hits do
			count += 1
			local hit = hits[count]
			if hit == nil then
				hit = {}
				hits[count] = hit
			end
			hit.Matrix = nil
			hit.Item = source.Item
			hit.X = source.X
			hit.Y = source.Y
			hit.Width = source.Width
			hit.Height = source.Height
			hit.Radii = source.Radii
			hit.Clip = source.Clip
			hit.Target = source.Target
		end
		Scene.hitCount = count
		for _, region in saved.drags do
			table.insert(Scene.dragRegions, region)
		end
		for _, region in saved.excludes do
			table.insert(Scene.dragExcludes, region)
		end
	end

	local function paint(
		item: Item,
		list: any,
		scale: number,
		originX: number,
		originY: number,
		parent: Box?,
		clip: number?,
		bounds: { number }?,
		matrix: { number }?,
		opacity: number
	)
		local spec = item.spec
		if spec.Visible == false then
			return
		end
		local at = item.node * 32
		local x = originX + buffer.readf32(layoutOut, at)
		local y = originY + buffer.readf32(layoutOut, at + 4)
		local width = buffer.readf32(layoutOut, at + 8)
		local height = buffer.readf32(layoutOut, at + 12)
		local mine = false
		local itemBase, clipBase, glyphBase, transformBase, hitBase, dragBase, excludeBase = 0, 0, 0, 0, 0, 0, 0
		if Scene.reuse and not capturing and matrix == nil and (item.lastChange :: number) < frame then
			local saved = item.reuse
			if
				saved
				and saved.frame >= (item.lastChange :: number)
				and saved.x == x
				and saved.y == y
				and saved.width == width
				and saved.height == height
				and saved.scale == scale
				and saved.opacity == opacity
				and saved.layerDepth == layerDepth
				and saved.dragDepth == dragDepth
				and saved.windowWidth == windowBounds[3]
				and saved.windowHeight == windowBounds[4]
				and item.lastY == y
				and sameArea(saved.area, bounds)
				and (spec.CornerRadius ~= "concentric" or sameParent(saved.parent, parent))
			then
				replay(saved, list, clip)
				return
			end
			mine = true
			capturing = true
			unsafe = false
			itemBase, clipBase, glyphBase, transformBase = list:mark()
			hitBase = Scene.hitCount
			dragBase = #Scene.dragRegions
			excludeBase = #Scene.dragExcludes
		end
		if item.bounds == nil then
			item.bounds = { X = x, Y = y, Width = width, Height = height }
		else
			local b = item.bounds :: { X: number, Y: number, Width: number, Height: number }
			b.X, b.Y, b.Width, b.Height = x, y, width, height
		end
		local radii, smoothing = resolveCorners(spec, x, y, width, height, parent)
		local own = ownMatrix(spec, x, y, width, height)
		if own then
			matrix = multiply(matrix, own)
			unsafe = true
		end
		local transform = if matrix
			then list:pushTransform(
				matrix[1],
				matrix[2],
				matrix[3],
				matrix[4],
				matrix[5] * scale,
				matrix[6] * scale
			)
			else nil
		local originalOpacity = opacity
		local isLayer = spec.Layer == true
		if isLayer then
			list:layerBegin({
				X = x * scale,
				Y = y * scale,
				Width = width * scale,
				Height = height * scale,
				Opacity = opacity * (1 - math.clamp(spec.GroupTransparency or 0, 0, 1)),
				Radii = radii,
				RadiiScale = scale,
				Smoothing = smoothing,
				Clip = clip,
				Transform = transform,
			})
			transform = nil
			opacity = 1
		else
			opacity *= 1 - math.clamp(spec.GroupTransparency or 0, 0, 1)
		end
		local moving = item.lastY ~= nil and math.abs(y - item.lastY) > 0.001
		item.lastY = y
		if moving then
			Scene.motion = true
			unsafe = true
		end

		local isDrag = spec.DragRegion == true
		if isDrag then
			table.insert(Scene.dragRegions, { x, y, width, height })
			dragDepth += 1
		end

		if spec.PointerEvents ~= "None" then
			local element = item.element
			if
				dragDepth > (if isDrag then 1 else 0)
				and (
					next(element.Handlers) ~= nil
					or spec.Focusable == true
					or spec.TextInput == true
				)
			then
				table.insert(Scene.dragExcludes, { x, y, width, height })
			end
			local target = next(element.Handlers) ~= nil
				or spec.Focusable == true
				or spec.TextInput == true
				or spec.Cursor ~= nil
				or spec.BackgroundColor3 ~= nil
				or spec.Outline ~= nil
				or spec.Shadow ~= nil
			local count = Scene.hitCount + 1
			Scene.hitCount = count
			local hits = Scene.hits
			local hit = hits[count]
			if hit == nil then
				hit = {}
				hits[count] = hit
			end
			hit.Matrix = matrix
			hit.Item = item
			hit.X = x
			hit.Y = y
			hit.Width = width
			hit.Height = height
			hit.Radii = radii
			hit.Clip = bounds
			hit.Target = target
		end

		local visible = true
		if layerDepth == 0 then
			local vx, vy, vw, vh = x, y, width, height
			if matrix then
				vx, vy, vw, vh = boundsOf(matrix, x, y, width, height)
			end
			local pad = 1
			local cast = spec.Shadow
			if cast then
				pad += cast.Blur * 1.5
					+ math.abs(cast.Spread or 0)
					+ math.max(math.abs(cast.OffsetX or 0), math.abs(cast.OffsetY or 0))
			end
			local area = bounds or windowBounds
			-- Text that does not wrap can run past its box, so it is culled only above and below.
			local text = item.style ~= nil
			if text then
				pad += vh + (item.style :: Text.Style).Size
			end
			visible = vy + vh + pad > area[2]
				and vy - pad < area[4]
				and (text or (vx + vw + pad > area[1] and vx - pad < area[3]))
		end
		if isLayer then
			layerDepth += 1
		end

		local shadow = visible and spec.Shadow
		if shadow then
			local props = shadowProps
			props.X = (x + (shadow.OffsetX or 0)) * scale
			props.Y = (y + (shadow.OffsetY or 0)) * scale
			props.Width = width * scale
			props.Height = height * scale
			props.Colour = Color3.pack(shadow.Color3, fade(shadow.Transparency, opacity))
			props.Transform = transform
			props.Blur = shadow.Blur * scale
			props.Spread = (shadow.Spread or 0) * scale
			props.Radii = radii
			props.RadiiScale = scale
			props.Smoothing = smoothing
			props.Clip = clip
			list:shadow(props)
		end

		local blur = spec.BackdropBlur
		if visible and blur and blur > 0 then
			list:backdropBlur({
				X = x * scale,
				Y = y * scale,
				Width = width * scale,
				Height = height * scale,
				Blur = blur * scale,
				Ramp = (spec.BackdropBlurRamp or 0) * scale,
				Tint = 0,
				Radii = radii,
				RadiiScale = scale,
				Smoothing = smoothing,
				Transform = transform,
				Clip = clip,
			})
		end

		local outline = spec.Outline
		if visible and (spec.BackgroundColor3 or outline) then
			local props = rectProps
			props.X = x * scale
			props.Y = y * scale
			props.Width = width * scale
			props.Height = height * scale
			props.Fill = if spec.BackgroundColor3
				then Color3.pack(spec.BackgroundColor3, fade(spec.BackgroundTransparency, opacity))
				else nil
			props.Stroke = if outline
				then Color3.pack(outline.Color3, fade(outline.Transparency, opacity))
				else nil
			props.Transform = transform
			props.StrokeWidth = if outline then outline.Thickness * scale else nil
			props.Radii = radii
			props.RadiiScale = scale
			props.Smoothing = smoothing
			props.Clip = clip
			props.Gradient = if spec.Gradient
				then {
					Colour = Color3.pack(
						spec.Gradient.Color3,
						fade(spec.Gradient.Transparency, opacity)
					),
					Angle = spec.Gradient.Angle or 90,
				}
				else nil
			list:rect(props)
		end

		if visible and item.style then
			local left = buffer.readf32(layoutOut, at + 16)
			local right = buffer.readf32(layoutOut, at + 20)
			local top = buffer.readf32(layoutOut, at + 24)
			local bottom = buffer.readf32(layoutOut, at + 28)
			Text.emit(
				list,
				item.style,
				Color3.pack(spec.TextColor3 or BLACK, fade(spec.TextTransparency, opacity)),
				x + left,
				y + top,
				width - left - right,
				height - top - bottom,
				scale,
				clip,
				transform,
				moving
			)
		end

		if visible and item.class == "Glyph" and spec.Glyph then
			local size = math.min(width, height)
			local first = list:glyphCount()
			list:glyph(Glyphs.id(spec.Glyph), 0, size * scale, x * scale, (y + size) * scale)
			list:text({
				X = x * scale,
				Y = y * scale,
				Width = width * scale,
				Height = height * scale,
				Colour = Color3.pack(
					spec.TextColor3 or BLACK,
					fade(spec.TextTransparency, opacity)
				),
				First = first,
				Count = 1,
				Clip = clip,
				Transform = transform,
				Smooth = moving,
			})
		end

		if visible and item.class == "ImageLabel" and spec.Image then
			local image = spec.Image
			if type(image) == "string" then
				image = Images.load(image)
			end
			unsafe = true
			if image.Id ~= nil then
				list:image({
					X = x * scale,
					Y = y * scale,
					Width = width * scale,
					Height = height * scale,
					Id = image.Id,
					Tint = Color3.pack(
						spec.ImageColor3 or WHITE,
						fade(spec.ImageTransparency, opacity)
					),
					Fit = IMAGE_FIT[spec.ScaleType or "Stretch"] or 0,
					Mask = spec.ImageMask,
					Nearest = spec.Sampling == "Nearest",
					Radii = radii,
					RadiiScale = scale,
					Smoothing = smoothing,
					Transform = transform,
					Clip = clip,
				})
			end
		end

		local childClip = clip
		local childBounds = bounds
		if spec.ClipsDescendants then
			local cx, cy, cw, ch = x, y, width, height
			if matrix then
				cx, cy, cw, ch = boundsOf(matrix, x, y, width, height)
			end
			childClip = list:pushClip(
				cx * scale,
				cy * scale,
				cw * scale,
				ch * scale,
				clip,
				if matrix
						and (matrix[1] ~= 1 or matrix[2] ~= 0 or matrix[3] ~= 0 or matrix[4] ~= 1)
					then nil
					else radii,
				scale
			)
			if bounds then
				childBounds = {
					math.max(bounds[1], cx),
					math.max(bounds[2], cy),
					math.min(bounds[3], cx + cw),
					math.min(bounds[4], cy + ch),
				}
			else
				childBounds = { cx, cy, cx + cw, cy + ch }
			end
		end
		local box: Box =
			{ X = x, Y = y, Width = width, Height = height, Radii = radii, Smoothing = smoothing }
		local offset = spec.ScrollOffset
		local shiftX = if offset then (offset.X or 0) else 0
		local shiftY = if offset then (offset.Y or 0) else 0
		local outs = item.element.Outs
		local contentWidth, contentHeight = 0, 0
		local orderedChildren = item.children
		local hasZ = false
		for _, child in item.children do
			if child.spec.ZIndex ~= nil then
				hasZ = true
				break
			end
		end
		if hasZ then
			local entries = {}
			for idx, child in item.children do
				entries[idx] = { Child = child, Index = idx, Z = child.spec.ZIndex or 0 }
			end
			table.sort(entries, function(a, b)
				if a.Z ~= b.Z then
					return a.Z < b.Z
				end
				return a.Index < b.Index
			end)
			orderedChildren = {}
			for idx, entry in entries do
				orderedChildren[idx] = entry.Child
			end
		end

		for _, child in orderedChildren do
			paint(
				child,
				list,
				scale,
				x - shiftX,
				y - shiftY,
				box,
				childClip,
				childBounds,
				if isLayer then nil else matrix,
				if isLayer then 1 else opacity
			)
			if outs.ContentSize then
				local childAt = child.node * 32
				local right = buffer.readf32(layoutOut, childAt)
					+ buffer.readf32(layoutOut, childAt + 8)
				local bottom = buffer.readf32(layoutOut, childAt + 4)
					+ buffer.readf32(layoutOut, childAt + 12)
				contentWidth = math.max(contentWidth, right)
				contentHeight = math.max(contentHeight, bottom)
			end
		end
		if isLayer then
			layerDepth -= 1
			list:layerEnd()
		end
		if isDrag then
			dragDepth -= 1
		end
		local function report(name: string, a: number, b: number)
			local target = outs[name]
			if target then
				local current = State.peek(target)
				if type(current) ~= "table" or current.X ~= a or current.Y ~= b then
					target:set({ X = a, Y = b })
				end
			end
		end
		report("AbsolutePosition", x, y)
		report("AbsoluteSize", width, height)
		report(
			"ContentSize",
			contentWidth + buffer.readf32(layoutOut, at + 20),
			contentHeight + buffer.readf32(layoutOut, at + 28)
		)
		if mine then
			capturing = false
			local _, _, _, transformsNow = list:mark()
			if unsafe or transformsNow ~= transformBase or matrix ~= nil then
				item.reuse = nil
			else
				local hits = {}
				for index = hitBase + 1, Scene.hitCount do
					local source = Scene.hits[index]
					hits[#hits + 1] = {
						Item = source.Item,
						X = source.X,
						Y = source.Y,
						Width = source.Width,
						Height = source.Height,
						Radii = source.Radii,
						Clip = source.Clip,
						Target = source.Target,
					}
				end
				local drags, excludes = {}, {}
				for index = dragBase + 1, #Scene.dragRegions do
					drags[#drags + 1] = Scene.dragRegions[index]
				end
				for index = excludeBase + 1, #Scene.dragExcludes do
					excludes[#excludes + 1] = Scene.dragExcludes[index]
				end
				local parentValues = nil
				if parent then
					local parentRadii = parent.Radii
					parentValues = {
						parent.X,
						parent.Y,
						parent.Width,
						parent.Height,
						parent.Smoothing,
						parentRadii[1],
						parentRadii[2],
						parentRadii[3],
						parentRadii[4],
					}
				end
				item.reuse = {
					segment = list:capture(itemBase, clipBase, glyphBase),
					frame = frame,
					x = x,
					y = y,
					width = width,
					height = height,
					scale = scale,
					opacity = originalOpacity,
					area = if bounds then { bounds[1], bounds[2], bounds[3], bounds[4] } else nil,
					layerDepth = layerDepth,
					dragDepth = dragDepth,
					windowWidth = windowBounds[3],
					windowHeight = windowBounds[4],
					parent = parentValues,
					hits = hits,
					drags = drags,
					excludes = excludes,
				}
			end
		end
	end

	local retained: { root: Item?, scale: number }? = nil

	function Scene.rootItem(): Item?
		return if retained then retained.root else nil
	end

	function Scene.reset()
		if retained then
			if retained.root then
				discard(retained.root)
			end
			retained = nil
			layout = nil
			bySlot = {}
		end
	end

	function Scene.render(
		root: Elements.Element,
		list: any,
		width: number,
		height: number,
		scale: number
	)
		if not Elements.is(root) then
			error("Scene.render needs an element such as Frame { ... }, not a plain table", 2)
		end
		if retained and retained.scale ~= scale then
			Scene.reset()
		end
		currentScale = scale
		frame += 1
		capturing = false
		if retained == nil then
			layout = if kind == "yoga" or Clover.newLayout == nil
				then YogaLayout.new(scale)
				else Clover.newLayout(scale)
			bySlot = {}
			retained = { root = nil, scale = scale }
		end
		local state = retained :: { root: Item?, scale: number }

		local started = os.clock()
		local before = state.root
		if before and before.class ~= root.Class then
			discard(before)
			before = nil
		end
		local item = reconcile(before, root, false)
		state.root = item
		local built = os.clock()
		layoutOut = layout:compute(item.node, width, height, measure)
		local laidOut = os.clock()
		Scene.hitCount = 0
		Scene.motion = false
		Scene.dragRegions = {}
		Scene.dragExcludes = {}
		dragDepth = 0
		layerDepth = 0
		windowBounds[3], windowBounds[4] = width, height
		paint(item, list, scale, 0, 0, nil, nil, nil, nil, 1)
		local hits = Scene.hits
		for index = #hits, Scene.hitCount + 1, -1 do
			hits[index] = nil
		end
		local painted = os.clock()
		Profile.add("reconcile", built - started)
		Profile.add("layout", laidOut - built)
		Profile.add("paint", painted - laidOut)
	end

	return Scene
end

local default = create()
default.new = create

return default
