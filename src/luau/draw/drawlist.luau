local Color3 = require("./color3")

local NONE = 0xFFFFFFFF

local Size = {
	Header = 48,
	Clip = 40,
	Transform = 24,
	Glyph = 20,
	Item = 64,
}

local Header = {
	Version = 0,
	ItemCount = 4,
	ClipCount = 8,
	GlyphCount = 12,
	Width = 16,
	Height = 20,
	Scale = 24,
	TransformCount = 28,
	ClearColour = 32,
}

local Clip = {
	X = 0,
	Y = 4,
	Width = 8,
	Height = 12,
	RadiusTopLeft = 16,
	RadiusTopRight = 20,
	RadiusBottomRight = 24,
	RadiusBottomLeft = 28,
	Smoothing = 32,
	Parent = 36,
}

local Item = {
	Kind = 0,
	Flags = 4,
	X = 8,
	Y = 12,
	Width = 16,
	Height = 20,
	Fill = 24,
	Stroke = 28,
	StrokeWidth = 32,
	RadiusTopLeft = 36,
	RadiusTopRight = 40,
	RadiusBottomRight = 44,
	RadiusBottomLeft = 48,
	Clip = 52,
	A = 56,
	B = 60,
}

local Kind = {
	Rect = 0,
	Shadow = 1,
	Text = 2,
	Image = 3,
	LayerBegin = 4,
	LayerEnd = 5,
	BackdropBlur = 6,
}

export type Radii = number | { number }

export type RectProps = {
	RadiiScale: number?,
	Gradient: { Colour: number, Angle: number }?,
	Transform: number?,
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Fill: number?,
	Stroke: number?,
	StrokeWidth: number?,
	Radii: Radii?,
	Smoothing: number?,
	Clip: number?,
}

export type ShadowProps = {
	RadiiScale: number?,
	Transform: number?,
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Colour: number,
	Blur: number,
	Spread: number?,
	Radii: Radii?,
	Smoothing: number?,
	Clip: number?,
}

export type ImageProps = {
	RadiiScale: number?,
	Transform: number?,
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Id: number,
	Tint: number?,
	Fit: number?,
	Mask: boolean?,
	Nearest: boolean?,
	Radii: Radii?,
	Smoothing: number?,
	Clip: number?,
}

export type TextProps = {
	Smooth: boolean?,
	Transform: number?,
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Colour: number,
	First: number,
	Count: number,
	Clip: number?,
}

export type LayerProps = {
	RadiiScale: number?,
	Transform: number?,
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Opacity: number?,
	Radii: Radii?,
	Smoothing: number?,
	Clip: number?,
}

export type BackdropBlurProps = {
	RadiiScale: number?,
	Transform: number?,
	X: number,
	Y: number,
	Width: number,
	Height: number,
	Blur: number,
	Ramp: number?,
	Tint: number?,
	Radii: Radii?,
	Smoothing: number?,
	Clip: number?,
}

export type DrawList = {
	Width: number,
	Height: number,
	Scale: number,
	ClearColour: number,
	_items: buffer,
	_itemCount: number,
	_clips: buffer,
	_clipCount: number,
	_transforms: buffer,
	_transformCount: number,
	_lastTransform: { number },
	_glyphs: buffer,
	_glyphCount: number,
	_out: buffer,
}

local DrawList = {}
DrawList.__index = DrawList

local function grow(source: buffer, used: number, needed: number): buffer
	local capacity = buffer.len(source)
	if needed <= capacity then
		return source
	end
	local larger = buffer.create(math.max(capacity * 2, needed))
	buffer.copy(larger, 0, source, 0, used)
	return larger
end

local function corners(radii: Radii?, scale: number?): (number, number, number, number)
	if radii == nil then
		return 0, 0, 0, 0
	end
	local factor = scale or 1
	if type(radii) == "number" then
		local value = radii * factor
		return value, value, value, value
	end
	return (radii[1] or 0) * factor,
		(radii[2] or 0) * factor,
		(radii[3] or 0) * factor,
		(radii[4] or 0) * factor
end

local function smoothingByte(smoothing: number?): number
	return math.floor(math.clamp(smoothing or 0, 0, 1) * 255 + 0.5)
end

function DrawList.new(): DrawList
	local self = setmetatable({}, DrawList)
	self.Width = 0
	self.Height = 0
	self.Scale = 1
	self.ClearColour = Color3.pack(Color3.new(0, 0, 0))
	self._items = buffer.create(Size.Item * 256)
	self._itemCount = 0
	self._clips = buffer.create(Size.Clip * 16)
	self._clipCount = 0
	self._transforms = buffer.create(Size.Transform * 16)
	self._transformCount = 0
	self._lastTransform = {}
	self._glyphs = buffer.create(Size.Glyph * 256)
	self._glyphCount = 0
	self._out = buffer.create(Size.Header)
	return self :: any
end

function DrawList.reset(
	self: DrawList,
	width: number,
	height: number,
	scale: number,
	clearColour: number
)
	self.Width = width
	self.Height = height
	self.Scale = scale
	self.ClearColour = clearColour
	self._itemCount = 0
	self._clipCount = 0
	self._transformCount = 0
	self._lastTransform = {}
	self._glyphCount = 0
end

function DrawList.pushClip(
	self: DrawList,
	x: number,
	y: number,
	width: number,
	height: number,
	parent: number?,
	radii: { number }?,
	radiiScale: number?
): number
	local index = self._clipCount
	self._clips = grow(self._clips, index * Size.Clip, (index + 1) * Size.Clip)
	local at = index * Size.Clip
	local clips = self._clips
	buffer.writef32(clips, at + Clip.X, x)
	buffer.writef32(clips, at + Clip.Y, y)
	buffer.writef32(clips, at + Clip.Width, width)
	buffer.writef32(clips, at + Clip.Height, height)
	buffer.writef32(
		clips,
		at + Clip.RadiusTopLeft,
		if radii then radii[1] * (radiiScale or 1) else 0
	)
	buffer.writef32(
		clips,
		at + Clip.RadiusTopRight,
		if radii then radii[2] * (radiiScale or 1) else 0
	)
	buffer.writef32(
		clips,
		at + Clip.RadiusBottomRight,
		if radii then radii[3] * (radiiScale or 1) else 0
	)
	buffer.writef32(
		clips,
		at + Clip.RadiusBottomLeft,
		if radii then radii[4] * (radiiScale or 1) else 0
	)
	buffer.writef32(clips, at + Clip.Smoothing, 0)
	buffer.writeu32(clips, at + Clip.Parent, parent or NONE)
	self._clipCount = index + 1
	return index
end

function DrawList.pushTransform(
	self: DrawList,
	a: number,
	b: number,
	c: number,
	d: number,
	tx: number,
	ty: number
): number
	local count = self._transformCount
	local last = self._lastTransform
	if
		count > 0
		and last[1] == a
		and last[2] == b
		and last[3] == c
		and last[4] == d
		and last[5] == tx
		and last[6] == ty
	then
		return count
	end
	self._lastTransform = { a, b, c, d, tx, ty }
	if count >= 65534 then
		error("a frame has more than 65534 different transforms", 2)
	end
	self._transforms = grow(self._transforms, count * Size.Transform, (count + 1) * Size.Transform)
	local at = count * Size.Transform
	local out = self._transforms
	buffer.writef32(out, at, a)
	buffer.writef32(out, at + 4, b)
	buffer.writef32(out, at + 8, c)
	buffer.writef32(out, at + 12, d)
	buffer.writef32(out, at + 16, tx)
	buffer.writef32(out, at + 20, ty)
	self._transformCount = count + 1
	return count + 1
end

local function startItem(self: DrawList): (buffer, number)
	local index = self._itemCount
	self._items = grow(self._items, index * Size.Item, (index + 1) * Size.Item)
	self._itemCount = index + 1
	return self._items, index * Size.Item
end

function DrawList.rect(self: DrawList, props: RectProps)
	local items, at = startItem(self)
	local tl, tr, br, bl = corners(props.Radii, props.RadiiScale)
	local gradient = props.Gradient
	buffer.writeu32(items, at + Item.Kind, Kind.Rect)
	buffer.writeu32(
		items,
		at + Item.Flags,
		smoothingByte(props.Smoothing) * 256
			+ (props.Transform or 0) * 65536
			+ (if gradient then 2 else 0)
	)
	buffer.writef32(items, at + Item.X, props.X)
	buffer.writef32(items, at + Item.Y, props.Y)
	buffer.writef32(items, at + Item.Width, props.Width)
	buffer.writef32(items, at + Item.Height, props.Height)
	buffer.writeu32(items, at + Item.Fill, props.Fill or 0)
	buffer.writeu32(items, at + Item.Stroke, props.Stroke or 0)
	buffer.writef32(items, at + Item.StrokeWidth, props.StrokeWidth or 0)
	buffer.writef32(items, at + Item.RadiusTopLeft, tl)
	buffer.writef32(items, at + Item.RadiusTopRight, tr)
	buffer.writef32(items, at + Item.RadiusBottomRight, br)
	buffer.writef32(items, at + Item.RadiusBottomLeft, bl)
	buffer.writeu32(items, at + Item.Clip, props.Clip or NONE)
	buffer.writeu32(items, at + Item.A, if gradient then gradient.Colour else 0)
	buffer.writef32(items, at + Item.B, if gradient then gradient.Angle else 0)
end

function DrawList.shadow(self: DrawList, props: ShadowProps)
	local items, at = startItem(self)
	local tl, tr, br, bl = corners(props.Radii, props.RadiiScale)
	buffer.writeu32(items, at + Item.Kind, Kind.Shadow)
	buffer.writeu32(
		items,
		at + Item.Flags,
		smoothingByte(props.Smoothing) * 256 + (props.Transform or 0) * 65536
	)
	buffer.writef32(items, at + Item.X, props.X)
	buffer.writef32(items, at + Item.Y, props.Y)
	buffer.writef32(items, at + Item.Width, props.Width)
	buffer.writef32(items, at + Item.Height, props.Height)
	buffer.writeu32(items, at + Item.Fill, props.Colour)
	buffer.writeu32(items, at + Item.Stroke, 0)
	buffer.writef32(items, at + Item.StrokeWidth, 0)
	buffer.writef32(items, at + Item.RadiusTopLeft, tl)
	buffer.writef32(items, at + Item.RadiusTopRight, tr)
	buffer.writef32(items, at + Item.RadiusBottomRight, br)
	buffer.writef32(items, at + Item.RadiusBottomLeft, bl)
	buffer.writeu32(items, at + Item.Clip, props.Clip or NONE)
	buffer.writef32(items, at + Item.A, props.Blur)
	buffer.writef32(items, at + Item.B, props.Spread or 0)
end

function DrawList.image(self: DrawList, props: ImageProps)
	local items, at = startItem(self)
	local tl, tr, br, bl = corners(props.Radii, props.RadiiScale)
	buffer.writeu32(items, at + Item.Kind, Kind.Image)
	buffer.writeu32(
		items,
		at + Item.Flags,
		(props.Fit or 0)
			+ (if props.Mask then 8 else 0)
			+ (if props.Nearest then 16 else 0)
			+ smoothingByte(props.Smoothing) * 256
			+ (props.Transform or 0) * 65536
	)
	buffer.writef32(items, at + Item.X, props.X)
	buffer.writef32(items, at + Item.Y, props.Y)
	buffer.writef32(items, at + Item.Width, props.Width)
	buffer.writef32(items, at + Item.Height, props.Height)
	buffer.writeu32(items, at + Item.Fill, props.Tint or 0xFFFFFFFF)
	buffer.writeu32(items, at + Item.Stroke, 0)
	buffer.writef32(items, at + Item.StrokeWidth, 0)
	buffer.writef32(items, at + Item.RadiusTopLeft, tl)
	buffer.writef32(items, at + Item.RadiusTopRight, tr)
	buffer.writef32(items, at + Item.RadiusBottomRight, br)
	buffer.writef32(items, at + Item.RadiusBottomLeft, bl)
	buffer.writeu32(items, at + Item.Clip, props.Clip or NONE)
	buffer.writeu32(items, at + Item.A, props.Id)
	buffer.writeu32(items, at + Item.B, 0)
end

function DrawList.glyphCount(self: DrawList): number
	return self._glyphCount
end

function DrawList.glyph(
	self: DrawList,
	font: number,
	glyph: number,
	size: number,
	x: number,
	y: number
)
	local index = self._glyphCount
	self._glyphs = grow(self._glyphs, index * Size.Glyph, (index + 1) * Size.Glyph)
	local at = index * Size.Glyph
	local glyphs = self._glyphs
	buffer.writeu32(glyphs, at, font)
	buffer.writeu32(glyphs, at + 4, glyph)
	buffer.writef32(glyphs, at + 8, size)
	buffer.writef32(glyphs, at + 12, x)
	buffer.writef32(glyphs, at + 16, y)
	self._glyphCount = index + 1
end

function DrawList.copyGlyphs(self: DrawList, first: number): buffer
	local bytes = (self._glyphCount - first) * Size.Glyph
	local copy = buffer.create(bytes)
	buffer.copy(copy, 0, self._glyphs, first * Size.Glyph, bytes)
	return copy
end

function DrawList.appendGlyphs(self: DrawList, glyphs: buffer)
	local bytes = buffer.len(glyphs)
	local used = self._glyphCount * Size.Glyph
	self._glyphs = grow(self._glyphs, used, used + bytes)
	buffer.copy(self._glyphs, used, glyphs, 0, bytes)
	self._glyphCount += bytes // Size.Glyph
end

function DrawList.text(self: DrawList, props: TextProps)
	local items, at = startItem(self)
	buffer.writeu32(items, at + Item.Kind, Kind.Text)
	buffer.writeu32(
		items,
		at + Item.Flags,
		(props.Transform or 0) * 65536 + (if props.Smooth then 1 else 0)
	)
	buffer.writef32(items, at + Item.X, props.X)
	buffer.writef32(items, at + Item.Y, props.Y)
	buffer.writef32(items, at + Item.Width, props.Width)
	buffer.writef32(items, at + Item.Height, props.Height)
	buffer.writeu32(items, at + Item.Fill, props.Colour)
	buffer.writeu32(items, at + Item.Stroke, 0)
	buffer.writef32(items, at + Item.StrokeWidth, 0)
	buffer.writef32(items, at + Item.RadiusTopLeft, 0)
	buffer.writef32(items, at + Item.RadiusTopRight, 0)
	buffer.writef32(items, at + Item.RadiusBottomRight, 0)
	buffer.writef32(items, at + Item.RadiusBottomLeft, 0)
	buffer.writeu32(items, at + Item.Clip, props.Clip or NONE)
	buffer.writeu32(items, at + Item.A, props.First)
	buffer.writeu32(items, at + Item.B, props.Count)
end

function DrawList.layerBegin(self: DrawList, props: LayerProps)
	local items, at = startItem(self)
	local tl, tr, br, bl = corners(props.Radii, props.RadiiScale)
	buffer.writeu32(items, at + Item.Kind, Kind.LayerBegin)
	buffer.writeu32(
		items,
		at + Item.Flags,
		smoothingByte(props.Smoothing) * 256 + (props.Transform or 0) * 65536
	)
	buffer.writef32(items, at + Item.X, props.X)
	buffer.writef32(items, at + Item.Y, props.Y)
	buffer.writef32(items, at + Item.Width, props.Width)
	buffer.writef32(items, at + Item.Height, props.Height)
	buffer.writeu32(items, at + Item.Fill, 0)
	buffer.writeu32(items, at + Item.Stroke, 0)
	buffer.writef32(items, at + Item.StrokeWidth, 0)
	buffer.writef32(items, at + Item.RadiusTopLeft, tl)
	buffer.writef32(items, at + Item.RadiusTopRight, tr)
	buffer.writef32(items, at + Item.RadiusBottomRight, br)
	buffer.writef32(items, at + Item.RadiusBottomLeft, bl)
	buffer.writeu32(items, at + Item.Clip, props.Clip or NONE)
	buffer.writef32(items, at + Item.A, math.clamp(props.Opacity or 1, 0, 1))
	buffer.writeu32(items, at + Item.B, if props.Transform then props.Transform - 1 else NONE)
end

function DrawList.layerEnd(self: DrawList)
	local items, at = startItem(self)
	buffer.fill(items, at, 0, Size.Item)
	buffer.writeu32(items, at + Item.Kind, Kind.LayerEnd)
	buffer.writeu32(items, at + Item.Clip, NONE)
end

function DrawList.backdropBlur(self: DrawList, props: BackdropBlurProps)
	local items, at = startItem(self)
	local tl, tr, br, bl = corners(props.Radii, props.RadiiScale)
	buffer.writeu32(items, at + Item.Kind, Kind.BackdropBlur)
	buffer.writeu32(
		items,
		at + Item.Flags,
		smoothingByte(props.Smoothing) * 256 + (props.Transform or 0) * 65536
	)
	buffer.writef32(items, at + Item.X, props.X)
	buffer.writef32(items, at + Item.Y, props.Y)
	buffer.writef32(items, at + Item.Width, props.Width)
	buffer.writef32(items, at + Item.Height, props.Height)
	buffer.writeu32(items, at + Item.Fill, props.Tint or 0)
	buffer.writeu32(items, at + Item.Stroke, 0)
	buffer.writef32(items, at + Item.StrokeWidth, 0)
	buffer.writef32(items, at + Item.RadiusTopLeft, tl)
	buffer.writef32(items, at + Item.RadiusTopRight, tr)
	buffer.writef32(items, at + Item.RadiusBottomRight, br)
	buffer.writef32(items, at + Item.RadiusBottomLeft, bl)
	buffer.writeu32(items, at + Item.Clip, props.Clip or NONE)
	buffer.writef32(items, at + Item.A, math.max(props.Blur, 0))
	buffer.writef32(items, at + Item.B, props.Ramp or 0)
end

export type Segment = {
	items: buffer,
	clips: buffer,
	glyphs: buffer,
	itemCount: number,
	clipBase: number,
	glyphBase: number,
}

function DrawList.mark(self: DrawList): (number, number, number, number)
	return self._itemCount, self._clipCount, self._glyphCount, self._transformCount
end

-- Copies what was added after a mark, so it can be added again somewhere else in a later frame.
function DrawList.capture(
	self: DrawList,
	itemBase: number,
	clipBase: number,
	glyphBase: number
): Segment
	local itemBytes = (self._itemCount - itemBase) * Size.Item
	local clipBytes = (self._clipCount - clipBase) * Size.Clip
	local glyphBytes = (self._glyphCount - glyphBase) * Size.Glyph
	local items = buffer.create(itemBytes)
	buffer.copy(items, 0, self._items, itemBase * Size.Item, itemBytes)
	local clips = buffer.create(clipBytes)
	buffer.copy(clips, 0, self._clips, clipBase * Size.Clip, clipBytes)
	local glyphs = buffer.create(glyphBytes)
	buffer.copy(glyphs, 0, self._glyphs, glyphBase * Size.Glyph, glyphBytes)
	return {
		items = items,
		clips = clips,
		glyphs = glyphs,
		itemCount = self._itemCount - itemBase,
		clipBase = clipBase,
		glyphBase = glyphBase,
	}
end

-- Adds a captured segment again. Clip and glyph numbers are shifted to where they now start, and
-- references to the clip that surrounded the segment are pointed at the one surrounding it now.
function DrawList.replay(self: DrawList, segment: Segment, outer: number?)
	local outerClip = outer or NONE
	local clipShift = self._clipCount - segment.clipBase
	local glyphShift = self._glyphCount - segment.glyphBase
	local clipBase = segment.clipBase

	local clipBytes = buffer.len(segment.clips)
	local clipUsed = self._clipCount * Size.Clip
	self._clips = grow(self._clips, clipUsed, clipUsed + clipBytes)
	local clips = self._clips
	buffer.copy(clips, clipUsed, segment.clips, 0, clipBytes)
	for at = clipUsed + Clip.Parent, clipUsed + clipBytes - Size.Clip + Clip.Parent, Size.Clip do
		local parent = buffer.readu32(clips, at)
		buffer.writeu32(clips, at, if parent == NONE or parent < clipBase then outerClip else parent + clipShift)
	end
	self._clipCount += clipBytes // Size.Clip

	local glyphBytes = buffer.len(segment.glyphs)
	local glyphUsed = self._glyphCount * Size.Glyph
	self._glyphs = grow(self._glyphs, glyphUsed, glyphUsed + glyphBytes)
	buffer.copy(self._glyphs, glyphUsed, segment.glyphs, 0, glyphBytes)
	self._glyphCount += glyphBytes // Size.Glyph

	local itemBytes = buffer.len(segment.items)
	local itemUsed = self._itemCount * Size.Item
	self._items = grow(self._items, itemUsed, itemUsed + itemBytes)
	local items = self._items
	buffer.copy(items, itemUsed, segment.items, 0, itemBytes)
	for at = itemUsed, itemUsed + itemBytes - Size.Item, Size.Item do
		local kind = buffer.readu32(items, at + Item.Kind)
		if kind ~= Kind.LayerEnd then
			local clip = buffer.readu32(items, at + Item.Clip)
			buffer.writeu32(items, at + Item.Clip, if clip == NONE or clip < clipBase then outerClip else clip + clipShift)
			if kind == Kind.Text then
				buffer.writeu32(items, at + Item.A, buffer.readu32(items, at + Item.A) + glyphShift)
			end
		end
	end
	self._itemCount += segment.itemCount
end

function DrawList.finish(self: DrawList): buffer
	local clipBytes = self._clipCount * Size.Clip
	local glyphBytes = self._glyphCount * Size.Glyph
	local itemBytes = self._itemCount * Size.Item
	local transformBytes = self._transformCount * Size.Transform
	local total = Size.Header + clipBytes + transformBytes + glyphBytes + itemBytes
	if buffer.len(self._out) < total then
		self._out = buffer.create(math.max(total, buffer.len(self._out) * 2))
	end
	local out = self._out
	buffer.fill(out, 0, 0, Size.Header)
	buffer.writeu32(out, Header.Version, 1)
	buffer.writeu32(out, Header.ItemCount, self._itemCount)
	buffer.writeu32(out, Header.ClipCount, self._clipCount)
	buffer.writeu32(out, Header.GlyphCount, self._glyphCount)
	buffer.writef32(out, Header.Width, self.Width)
	buffer.writef32(out, Header.Height, self.Height)
	buffer.writef32(out, Header.Scale, self.Scale)
	buffer.writeu32(out, Header.TransformCount, self._transformCount)
	buffer.writeu32(out, Header.ClearColour, self.ClearColour)
	buffer.copy(out, Size.Header, self._clips, 0, clipBytes)
	buffer.copy(out, Size.Header + clipBytes, self._transforms, 0, transformBytes)
	buffer.copy(out, Size.Header + clipBytes + transformBytes, self._glyphs, 0, glyphBytes)
	buffer.copy(
		out,
		Size.Header + clipBytes + transformBytes + glyphBytes,
		self._items,
		0,
		itemBytes
	)
	return out
end

return DrawList
