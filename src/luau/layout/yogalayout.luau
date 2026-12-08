local Flow = require("./flow/root")

local Edge = Flow.Edge
local UNSET = 0 / 0

local ALIGN_ITEMS =
	{ [0] = Flow.Align.Stretch, Flow.Align.FlexStart, Flow.Align.Center, Flow.Align.FlexEnd }
local ALIGN_SELF = {
	[0] = Flow.Align.Auto,
	Flow.Align.FlexStart,
	Flow.Align.Center,
	Flow.Align.FlexEnd,
	Flow.Align.Stretch,
}
local JUSTIFY = {
	[0] = Flow.Justify.FlexStart,
	Flow.Justify.Center,
	Flow.Justify.FlexEnd,
	Flow.Justify.SpaceBetween,
	Flow.Justify.SpaceAround,
	Flow.Justify.SpaceEvenly,
}
local MARGIN_EDGES = { [0] = Edge.Top, Edge.Right, Edge.Bottom, Edge.Left }

local YogaLayout = {}
YogaLayout.__index = YogaLayout

function YogaLayout.new(scale: number)
	local config = Flow.Config.new()
	config:setPointScaleFactor(scale)
	return setmetatable({
		config = config,
		nodes = {},
		spare = {},
		count = 0,
		measures = {},
		measured = {},
		slotOf = {},
		output = buffer.create(2048),
	}, YogaLayout)
end

function YogaLayout.create(self, text: boolean): number
	local slot = table.remove(self.spare)
	if slot == nil then
		self.count += 1
		slot = self.count
	end
	local node = Flow.Node.new(self.config)
	self.nodes[slot] = node
	self.slotOf[node] = slot
	if text then
		self.measures[slot] = true
	end
	return slot - 1
end

local function number(raw, index)
	return buffer.readf32(raw, index * 4)
end

local function length(raw, index, set, setPercent, setAuto)
	local kind, value = number(raw, index), number(raw, index + 1)
	if kind == 1 then
		set(value)
	elseif kind == 2 then
		setPercent(value * 100)
	elseif setAuto then
		setAuto()
	else
		set(UNSET)
	end
end

function YogaLayout.style(self, slot: number, raw: buffer)
	local node = self.nodes[slot + 1]
	node:setFlexDirection(
		if number(raw, 0) ~= 0 then Flow.FlexDirection.Row else Flow.FlexDirection.Column
	)
	node:setAlignItems(ALIGN_ITEMS[number(raw, 1)])
	node:setJustifyContent(JUSTIFY[number(raw, 2)])
	node:setFlexWrap(if number(raw, 3) ~= 0 then Flow.Wrap.Wrap else Flow.Wrap.NoWrap)
	node:setAlignSelf(ALIGN_SELF[number(raw, 4)])
	node:setPositionType(
		if number(raw, 5) ~= 0 then Flow.PositionType.Absolute else Flow.PositionType.Relative
	)
	node:setDisplay(if number(raw, 6) ~= 0 then Flow.Display.None else Flow.Display.Flex)
	length(raw, 7, function(v)
		node:setWidth(v)
	end, function(v)
		node:setWidthPercent(v)
	end, function()
		node:setWidthAuto()
	end)
	length(raw, 9, function(v)
		node:setHeight(v)
	end, function(v)
		node:setHeightPercent(v)
	end, function()
		node:setHeightAuto()
	end)
	node:setFlexGrow(number(raw, 11))
	node:setFlexShrink(number(raw, 12))
	length(raw, 13, function(v)
		node:setFlexBasis(v)
	end, function(v)
		node:setFlexBasisPercent(v)
	end, function()
		node:setFlexBasisAuto()
	end)
	length(raw, 15, function(v)
		node:setMinWidth(v)
	end, function(v)
		node:setMinWidthPercent(v)
	end)
	length(raw, 17, function(v)
		node:setMinHeight(v)
	end, function(v)
		node:setMinHeightPercent(v)
	end)
	length(raw, 19, function(v)
		node:setMaxWidth(v)
	end, function(v)
		node:setMaxWidthPercent(v)
	end)
	length(raw, 21, function(v)
		node:setMaxHeight(v)
	end, function(v)
		node:setMaxHeightPercent(v)
	end)
	node:setAspectRatio(number(raw, 23))
	node:setPadding(Edge.Top, number(raw, 24))
	node:setPadding(Edge.Right, number(raw, 25))
	node:setPadding(Edge.Bottom, number(raw, 26))
	node:setPadding(Edge.Left, number(raw, 27))
	node:setPosition(Edge.Left, number(raw, 28))
	node:setPosition(Edge.Top, number(raw, 29))
	node:setPosition(Edge.Right, number(raw, 30))
	node:setPosition(Edge.Bottom, number(raw, 31))
end

function YogaLayout.margins(
	self,
	slot: number,
	top: number,
	right: number,
	bottom: number,
	left: number
)
	local node = self.nodes[slot + 1]

	node:setMargin(Edge.Top, top)
	node:setMargin(Edge.Right, right)
	node:setMargin(Edge.Bottom, bottom)
	node:setMargin(Edge.Left, left)
end

function YogaLayout.margin(self, slot: number, edge: number, value: number)
	self.nodes[slot + 1]:setMargin(MARGIN_EDGES[edge], value)
end

function YogaLayout.dirty(self, slot: number)
	self.nodes[slot + 1]:markDirty()
end

function YogaLayout.insert(self, parent: number, child: number, index: number)
	self.nodes[parent + 1]:insertChild(self.nodes[child + 1], index)
end

function YogaLayout.detach(self, parent: number, child: number)
	self.nodes[parent + 1]:removeChild(self.nodes[child + 1])
end

function YogaLayout.free(self, slot: number)
	local node = self.nodes[slot + 1]
	if node == nil then
		return
	end
	local function walk(target)
		for index = 1, target:getChildCount() do
			walk(target:getChild(index))
		end
		local owner = self.slotOf[target]
		self.slotOf[target] = nil
		self.nodes[owner] = nil
		self.measures[owner] = nil
		self.measured[owner] = nil
		table.insert(self.spare, owner)
	end
	walk(node)
	node:freeRecursive()
end

function YogaLayout.compute(self, root: number, width: number, height: number, measure)
	local rootNode = self.nodes[root + 1]
	rootNode:setWidth(width)
	rootNode:setHeight(height)
	for slot in self.measures do
		local node = self.nodes[slot]
		if node ~= nil and not self.measured[slot] then
			self.measured[slot] = true
			node:setMeasureFunc(function(w, wm, h, hm)
				local resultWidth, resultHeight = measure(slot - 1, w, wm - 1, h, hm - 1)
				return { width = resultWidth, height = resultHeight }
			end)
		end
	end
	rootNode:calculateLayout(nil, nil, Flow.Direction.LTR)
	local size = self.count * 32
	if buffer.len(self.output) < size then
		self.output = buffer.create(math.max(size, buffer.len(self.output) * 2))
	end
	for slot, node in self.nodes do
		local at = (slot - 1) * 32
		buffer.writef32(self.output, at, node:getComputedLeft())
		buffer.writef32(self.output, at + 4, node:getComputedTop())
		buffer.writef32(self.output, at + 8, node:getComputedWidth())
		buffer.writef32(self.output, at + 12, node:getComputedHeight())
		buffer.writef32(self.output, at + 16, node:getComputedPadding(Edge.Left))
		buffer.writef32(self.output, at + 20, node:getComputedPadding(Edge.Right))
		buffer.writef32(self.output, at + 24, node:getComputedPadding(Edge.Top))
		buffer.writef32(self.output, at + 28, node:getComputedPadding(Edge.Bottom))
	end
	return self.output
end

return YogaLayout
