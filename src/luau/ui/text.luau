local Fonts = require("./fonts")

local SPACE = 32
local TAB = 9
local NEWLINE = 10
local RETURN = 13
local RECORD = 28
local CACHE_LIMIT = 4000
local EPSILON = 1e-6

export type Run = {
	Count: number,
	Size: number,
	BaseLevel: number,
	Bidirectional: boolean,
	Ids: { number },
	Clusters: { number },
	FontIds: { number },
	Levels: { number },
	Advances: { number },
	XOffsets: { number },
	YOffsets: { number },
	Space: { boolean },
	Newline: { boolean },
	BreakBefore: { boolean },
	HardBefore: { boolean },
	Prefix: { number },
	Ascent: number,
	Descent: number,
	LineGap: number,
	Width: number,
}

export type Style = {
	Font: number,
	Fallback: { number },
	Direction: string,
	Size: number,
	LineHeight: number,
	Wrap: boolean,
	Align: string,
	VerticalAlign: string,
	Text: string,
	Language: string?,
	MaxLines: number?,
	Truncate: string?,
}

export type Line = {
	First: number,
	Last: number,
	Width: number,
}

export type Layout = {
	Lines: { Line },
	Width: number,
	Truncated: boolean?,
}

local Text = {}

local cache: { [string]: Run } = {}
local runs: { [any]: Run } = setmetatable({}, { __mode = "k" }) :: any
local layouts: { [any]: any } = setmetatable({}, { __mode = "k" }) :: any
local cacheSize = 0

local function decode(shaped: any, text: string, size: number): Run
	local count = shaped.Count
	local glyphs = shaped.Glyphs
	local ids = table.create(count)
	local fontIds = table.create(count)
	local levels = table.create(count)
	local clusters = table.create(count)
	local advances = table.create(count)
	local xOffsets = table.create(count)
	local yOffsets = table.create(count)
	local space = table.create(count)
	local newline = table.create(count)
	local prefix = table.create(count + 1)
	prefix[0] = 0
	local bidirectional = shaped.BaseLevel % 2 == 1

	for index = 1, count do
		local at = (index - 1) * RECORD
		local cluster = buffer.readu32(glyphs, at + 4)
		local byte = string.byte(text, cluster + 1)
		local isNewline = byte == NEWLINE or byte == RETURN
		local level = buffer.readu32(glyphs, at + 24)
		ids[index] = buffer.readu32(glyphs, at)
		clusters[index] = cluster
		advances[index] = if isNewline then 0 else buffer.readf32(glyphs, at + 8)
		xOffsets[index] = buffer.readf32(glyphs, at + 12)
		yOffsets[index] = buffer.readf32(glyphs, at + 16)
		fontIds[index] = buffer.readu32(glyphs, at + 20)
		levels[index] = level
		space[index] = byte == SPACE or byte == TAB
		newline[index] = isNewline
		prefix[index] = prefix[index - 1] + advances[index]
		if level % 2 == 1 then
			bidirectional = true
		end
	end

	local allowed: { [number]: boolean } = {}
	for _, offset in shaped.Breaks do
		allowed[offset] = true
	end
	local mandatory: { [number]: boolean } = {}
	for _, offset in shaped.Hard do
		mandatory[offset] = true
	end
	local breakBefore = table.create(count, false)
	local hardBefore = table.create(count, false)
	for index = 2, count do
		local cluster = clusters[index]
		if cluster ~= clusters[index - 1] then
			breakBefore[index] = allowed[cluster] == true
			hardBefore[index] = mandatory[cluster] == true
		end
	end

	return {
		Count = count,
		Size = size,
		BaseLevel = shaped.BaseLevel,
		Bidirectional = bidirectional,
		Ids = ids,
		Clusters = clusters,
		FontIds = fontIds,
		Levels = levels,
		Advances = advances,
		XOffsets = xOffsets,
		YOffsets = yOffsets,
		Space = space,
		Newline = newline,
		BreakBefore = breakBefore,
		HardBefore = hardBefore,
		Prefix = prefix,
		Ascent = shaped.Ascent,
		Descent = shaped.Descent,
		LineGap = shaped.LineGap,
		Width = shaped.Width,
	}
end

function Text.shape(
	font: number,
	size: number,
	text: string,
	fallback: { number }?,
	direction: string?,
	language: string?
): Run
	local chain = if fallback and #fallback > 0 then table.concat(fallback, ",") else ""
	local key = `{font}|{size}|{chain}|{direction or "Auto"}|{language or ""}|{text}`
	local run = cache[key]
	if run == nil then
		if cacheSize >= CACHE_LIMIT then
			cache = {}
			cacheSize = 0
		end
		run = decode(
			Clover.shape(
				font,
				size,
				text,
				{ Fallback = fallback, Direction = direction, Language = language }
			),
			text,
			size
		)
		cache[key] = run
		cacheSize += 1
	end
	return run
end

function Text.clear()
	cache = {}
	cacheSize = 0
	table.clear(runs)
	table.clear(layouts)
end

local function trimmedWidth(run: Run, first: number, last: number): number
	while last >= first and (run.Space[last] or run.Newline[last]) do
		last -= 1
	end
	if last < first then
		return 0
	end
	return run.Prefix[last] - run.Prefix[first - 1]
end

function Text.layout(run: Run, maxWidth: number?, wrap: boolean, maxLines: number?): Layout
	local lines: { Line } = {}
	local widest = 0
	local count = run.Count
	local limit = if wrap and maxWidth then maxWidth else nil
	local start = 1
	local truncated = false

	while start <= count do
		if maxLines ~= nil and maxLines >= 1 and #lines >= maxLines then
			truncated = true
			break
		end
		local candidate: number? = nil
		local breakAt: number? = nil
		local index = start
		while index <= count do
			if index > start then
				if run.HardBefore[index] then
					breakAt = index
					break
				end
				if run.BreakBefore[index] then
					candidate = index
				end
			end
			if limit and trimmedWidth(run, start, index) > limit + EPSILON then
				if candidate then
					breakAt = candidate
				elseif index > start then
					breakAt = index
				else
					breakAt = start + 1
				end
				break
			end
			index += 1
		end

		local stop = if breakAt then breakAt - 1 else count
		if stop < start then
			stop = start
		end
		local width = trimmedWidth(run, start, stop)
		table.insert(lines, { First = start, Last = stop, Width = width })
		widest = math.max(widest, width)
		start = stop + 1
	end

	if not wrap and maxWidth ~= nil and widest > maxWidth + EPSILON then
		truncated = true
	end

	return { Lines = lines, Width = widest, Truncated = truncated }
end

function Text.visualOrder(levels: { number }, first: number, last: number): { number }
	local order = table.create(last - first + 1)
	local highest = 0
	local lowestOdd = math.huge
	for index = first, last do
		order[index - first + 1] = index
		local level = levels[index]
		highest = math.max(highest, level)
		if level % 2 == 1 then
			lowestOdd = math.min(lowestOdd, level)
		end
	end
	if lowestOdd == math.huge then
		return order
	end
	for level = highest, lowestOdd, -1 do
		local index = 1
		local length = #order
		while index <= length do
			if levels[order[index]] >= level then
				local stop = index
				while stop < length and levels[order[stop + 1]] >= level do
					stop += 1
				end
				local low, high = index, stop
				while low < high do
					order[low], order[high] = order[high], order[low]
					low += 1
					high -= 1
				end
				index = stop + 1
			else
				index += 1
			end
		end
	end
	return order
end

function Text.style(props: { [string]: any }): Style
	local font, fallback = Fonts.chain(props.FontFace, props.FontWeight)
	return {
		Font = font,
		Fallback = fallback,
		Direction = props.TextDirection or "Auto",
		Size = props.TextSize or 15,
		LineHeight = props.LineHeight or 1.3,
		Wrap = props.TextWrapped ~= false,
		Align = props.TextXAlignment or "Start",
		VerticalAlign = props.TextYAlignment or "Top",
		Text = props.Text or "",
		Language = props.TextLanguage,
		MaxLines = props.MaxLines,
		Truncate = props.TextTruncate,
	}
end

local function shapeStyle(style: Style): Run
	local run = runs[style]
	if run == nil then
		run = Text.shape(
			style.Font,
			style.Size,
			style.Text,
			style.Fallback,
			style.Direction,
			style.Language
		)
		runs[style] = run
	end
	return run
end

function Text.measure(style: Style, maxWidth: number?): (number, number)
	local run = shapeStyle(style)
	local layout = Text.layout(run, maxWidth, style.Wrap, style.MaxLines)
	local width = layout.Width
	if (style.Truncate == "Ellipsis" or style.Truncate == "AtEnd") and maxWidth ~= nil then
		width = math.min(width, maxWidth)
	end
	return width, #layout.Lines * style.Size * style.LineHeight
end

function Text.emit(
	list: any,
	style: Style,
	colour: number,
	x: number,
	y: number,
	width: number,
	height: number,
	scale: number,
	clip: number?,
	transform: number?,
	smooth: boolean?
)
	local run = shapeStyle(style)
	if run.Count == 0 then
		return
	end
	local cached = layouts[style]
	local layout
	if
		cached
		and cached.Width == width
		and cached.Wrap == style.Wrap
		and cached.MaxLines == style.MaxLines
	then
		layout = cached.Layout
	else
		layout = Text.layout(run, width, style.Wrap, style.MaxLines)
		layouts[style] = {
			Width = width,
			Wrap = style.Wrap,
			MaxLines = style.MaxLines,
			Layout = layout,
		}
	end
	local lineHeight = style.Size * style.LineHeight
	local contentHeight = #layout.Lines * lineHeight
	local top = y
	if style.VerticalAlign == "Center" then
		top = y + (height - contentHeight) / 2
	elseif style.VerticalAlign == "Bottom" then
		top = y + height - contentHeight
	end
	local align = style.Align
	if align == "Start" then
		align = if run.BaseLevel % 2 == 1 then "Right" else "Left"
	elseif align == "End" then
		align = if run.BaseLevel % 2 == 1 then "Left" else "Right"
	end

	local ellipsisRun: Run? = nil
	if
		(style.Truncate == "Ellipsis" or style.Truncate == "AtEnd")
		and layout.Truncated
		and #layout.Lines > 0
	then
		ellipsisRun = Text.shape(
			style.Font,
			style.Size,
			"\u{2026}",
			style.Fallback,
			style.Direction,
			style.Language
		)
	end

	local first = list:glyphCount()
	local physicalSize = style.Size * scale
	local entry = layouts[style]
	local placed = entry.Placed
	if
		placed
		and placed.Run == run
		and placed.Layout == layout
		and placed.X == x
		and placed.Y == y
		and placed.Height == height
		and placed.Scale == scale
		and placed.Size == style.Size
		and placed.LineHeight == style.LineHeight
		and placed.Align == style.Align
		and placed.VerticalAlign == style.VerticalAlign
		and placed.Truncate == style.Truncate
	then
		list:appendGlyphs(placed.Glyphs)
	else
		placed = nil
	end
	for index, line in if placed then {} else layout.Lines do
		local baseline = top
			+ (index - 1) * lineHeight
			+ (lineHeight - (run.Ascent + run.Descent)) / 2
			+ run.Ascent
		local lineFirst = line.First
		local lineLast = line.Last
		local lineWidth = line.Width
		local useEllipsis = ellipsisRun ~= nil and index == #layout.Lines
		if useEllipsis then
			local eRun = ellipsisRun :: Run
			local available = math.max(0, width - eRun.Width)
			local stop = lineLast
			while stop >= lineFirst and trimmedWidth(run, lineFirst, stop) > available + EPSILON do
				stop -= 1
			end
			while stop >= lineFirst and (run.Space[stop] or run.Newline[stop]) do
				stop -= 1
			end
			lineLast = stop
			lineWidth = trimmedWidth(run, lineFirst, lineLast) + eRun.Width
		end
		local pen = x
		if align == "Center" then
			pen = x + (width - lineWidth) / 2
		elseif align == "Right" then
			pen = x + width - lineWidth
		end
		if useEllipsis and run.BaseLevel % 2 == 1 then
			local eRun = ellipsisRun :: Run
			for g = 1, eRun.Count do
				if not eRun.Space[g] and not eRun.Newline[g] then
					list:glyph(
						eRun.FontIds[g],
						eRun.Ids[g],
						physicalSize,
						(pen + eRun.XOffsets[g]) * scale,
						(baseline - eRun.YOffsets[g]) * scale
					)
				end
				pen += eRun.Advances[g]
			end
		end
		if lineLast >= lineFirst then
			local order = if run.Bidirectional
				then Text.visualOrder(run.Levels, lineFirst, lineLast)
				else nil
			for position = lineFirst, lineLast do
				local glyph = if order then order[position - lineFirst + 1] else position
				if not run.Space[glyph] and not run.Newline[glyph] then
					list:glyph(
						run.FontIds[glyph],
						run.Ids[glyph],
						physicalSize,
						(pen + run.XOffsets[glyph]) * scale,
						(baseline - run.YOffsets[glyph]) * scale
					)
				end
				pen += run.Advances[glyph]
			end
		end
		if useEllipsis and run.BaseLevel % 2 == 0 then
			local eRun = ellipsisRun :: Run
			for g = 1, eRun.Count do
				if not eRun.Space[g] and not eRun.Newline[g] then
					list:glyph(
						eRun.FontIds[g],
						eRun.Ids[g],
						physicalSize,
						(pen + eRun.XOffsets[g]) * scale,
						(baseline - eRun.YOffsets[g]) * scale
					)
				end
				pen += eRun.Advances[g]
			end
		end
	end

	local count = list:glyphCount() - first
	if not placed then
		entry.Placed = {
			Run = run,
			Layout = layout,
			X = x,
			Y = y,
			Height = height,
			Scale = scale,
			Size = style.Size,
			LineHeight = style.LineHeight,
			Align = style.Align,
			VerticalAlign = style.VerticalAlign,
			Truncate = style.Truncate,
			Glyphs = list:copyGlyphs(first),
		}
	end
	if count > 0 then
		list:text({
			X = x * scale,
			Y = y * scale,
			Width = width * scale,
			Height = height * scale,
			Colour = colour,
			First = first,
			Count = count,
			Clip = clip,
			Transform = transform,
			Smooth = smooth,
		})
	end
end

function Text.caretX(style: Style, offset: number): number
	local run = shapeStyle(style)
	local x = 0
	for index = 1, run.Count do
		if run.Clusters[index] >= offset then
			break
		end
		x += run.Advances[index]
	end
	return x
end

function Text.caretAt(style: Style, x: number): number
	local run = shapeStyle(style)
	local total = #style.Text
	local position = 0
	local start = 0
	local index = 1
	while index <= run.Count do
		local cluster = run.Clusters[index]
		local width = 0
		local last = index
		while last <= run.Count and run.Clusters[last] == cluster do
			width += run.Advances[last]
			last += 1
		end
		local nextCluster = if last <= run.Count then run.Clusters[last] else total
		if x < position + width / 2 then
			return cluster
		end
		position += width
		start = nextCluster
		index = last
	end
	return start
end

local function lineOrder(run: Run, line: Line): { number }?
	return if run.Bidirectional then Text.visualOrder(run.Levels, line.First, line.Last) else nil
end

function Text.caretPosition(style: Style, offset: number, maxWidth: number?): (number, number, number)
	local run = shapeStyle(style)
	local lineHeight = style.Size * style.LineHeight
	if run.Count == 0 then
		return 0, 0, 1
	end
	local layout = Text.layout(run, maxWidth, style.Wrap, style.MaxLines)
	local lines = layout.Lines
	if #lines == 0 then
		return 0, 0, 1
	end

	local text = style.Text
	if offset >= #text and (string.sub(text, -1) == "\n" or string.sub(text, -1) == "\r") then
		local lineIdx = #lines + 1
		return 0, (lineIdx - 1) * lineHeight, lineIdx
	end

	local lineIndex = #lines
	for idx, line in lines do
		if idx < #lines then
			local nextLine = lines[idx + 1]
			if offset < run.Clusters[nextLine.First] then
				lineIndex = idx
				break
			end
		else
			lineIndex = idx
		end
	end

	local line = lines[lineIndex]
	local order = lineOrder(run, line)
	local x = 0
	for pos = line.First, line.Last do
		local g = if order then order[pos - line.First + 1] else pos
		if run.Clusters[g] < offset then
			x += run.Advances[g]
		end
	end
	return x, (lineIndex - 1) * lineHeight, lineIndex
end

function Text.caretAtPoint(style: Style, x: number, y: number, maxWidth: number?): number
	local run = shapeStyle(style)
	if run.Count == 0 then
		return 0
	end
	local lineHeight = style.Size * style.LineHeight
	local layout = Text.layout(run, maxWidth, style.Wrap, style.MaxLines)
	local lines = layout.Lines
	if #lines == 0 then
		return 0
	end
	local lineIndex = math.clamp(math.floor(y / lineHeight) + 1, 1, #lines)
	local line = lines[lineIndex]
	local order = lineOrder(run, line)
	local position = 0
	local total = #style.Text
	local bestOffset = run.Clusters[line.First]
	local bestDist = math.abs(x)

	local i = line.First
	while i <= line.Last do
		local g = if order then order[i - line.First + 1] else i
		local cluster = run.Clusters[g]
		local adv = run.Advances[g]
		local endOffset = if i < line.Last
			then run.Clusters[if order then order[i - line.First + 2] else i + 1]
			else (if lineIndex < #lines then run.Clusters[lines[lineIndex + 1].First] else total)
		local dLeft = math.abs(x - position)
		if dLeft < bestDist then
			bestDist = dLeft
			bestOffset = cluster
		end
		position += adv
		local dRight = math.abs(x - position)
		if dRight < bestDist then
			bestDist = dRight
			bestOffset = endOffset
		end
		i += 1
	end
	return bestOffset
end

function Text.selectionRects(
	style: Style,
	first: number,
	last: number,
	maxWidth: number?
): { { X: number, Y: number, Width: number, Height: number } }
	local rects = {}
	if first >= last then
		return rects
	end
	local run = shapeStyle(style)
	if run.Count == 0 then
		return rects
	end
	local lineHeight = style.Size * style.LineHeight
	local layout = Text.layout(run, maxWidth, style.Wrap, style.MaxLines)
	for lineIdx, line in layout.Lines do
		local order = lineOrder(run, line)
		local pen = 0
		local segStart: number? = nil
		local segWidth = 0
		for pos = line.First, line.Last do
			local g = if order then order[pos - line.First + 1] else pos
			local cluster = run.Clusters[g]
			local adv = run.Advances[g]
			local selected = cluster >= first and cluster < last
			if selected then
				if segStart == nil then
					segStart = pen
					segWidth = adv
				else
					segWidth += adv
				end
			else
				if segStart ~= nil then
					table.insert(rects, {
						X = segStart,
						Y = (lineIdx - 1) * lineHeight,
						Width = segWidth,
						Height = lineHeight,
					})
					segStart = nil
					segWidth = 0
				end
			end
			pen += adv
		end
		if segStart ~= nil then
			table.insert(rects, {
				X = segStart,
				Y = (lineIdx - 1) * lineHeight,
				Width = segWidth,
				Height = lineHeight,
			})
		end
	end
	return rects
end

function Text.moveVisual(style: Style, offset: number, delta: number, maxWidth: number?): number
	local run = shapeStyle(style)
	if run.Count == 0 then
		return 0
	end
	local layout = Text.layout(run, maxWidth, style.Wrap, style.MaxLines)
	local stops = { 0 }
	local seen = { [0] = true }
	for _, line in layout.Lines do
		local order = lineOrder(run, line)
		for pos = line.First, line.Last do
			local g = if order then order[pos - line.First + 1] else pos
			local c = run.Clusters[g]
			if not seen[c] then
				seen[c] = true
				table.insert(stops, c)
			end
		end
	end
	local total = #style.Text
	if not seen[total] then
		table.insert(stops, total)
	end
	local idx = table.find(stops, offset) or 1
	local nextIdx = math.clamp(idx + delta, 1, #stops)
	return stops[nextIdx]
end

function Text.moveVertical(
	style: Style,
	offset: number,
	lineDelta: number,
	preferredX: number?,
	maxWidth: number?
): number
	local cx, _, lineIndex = Text.caretPosition(style, offset, maxWidth)
	local lineHeight = style.Size * style.LineHeight
	local run = shapeStyle(style)
	local layout = Text.layout(run, maxWidth, style.Wrap, style.MaxLines)
	local totalLines = math.max(#layout.Lines, 1)
	local nextLine = math.clamp(lineIndex + lineDelta, 1, totalLines)
	return Text.caretAtPoint(style, preferredX or cx, (nextLine - 1) * lineHeight + lineHeight * 0.5, maxWidth)
end

return Text
