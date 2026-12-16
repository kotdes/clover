local Color3 = require("../draw/color3")
local Elements = require("../ui/elements")
local State = require("../state/state")
local System = require("../ui/system")
local Text = require("../ui/text")

local Frame = Elements.Frame
local Children = Elements.Children
local OnEvent = Elements.OnEvent
local Out = Elements.Out
local TextElement = Elements.Text
local peek = State.peek

local UNDO_LIMIT = 100
local MULTI_CLICK_TIME = 0.4
local MULTI_CLICK_DISTANCE = 5
local FAR = 1e6

export type Props = {
	Value: any,
	Mask: string?,
	Placeholder: string?,
	Size: any?,
	TextSize: number?,
	FontFace: string?,
	FontWeight: number?,
	PaddingX: number?,
	TextColor3: any?,
	PlaceholderColor3: any?,
	CaretColor3: any?,
	SelectionColor3: any?,
	BackgroundColor3: any?,
	Outline: any?,
	FocusOutline: any?,
	CornerRadius: any?,
	Focused: any?,
	Blink: any?,
	OnSubmit: ((string) -> ())?,
	OnCancel: (() -> ())?,
	OnChanged: ((string) -> ())?,
	OnFocus: (() -> ())?,
	OnBlur: (() -> ())?,
	AccessibleLabel: string?,
	AccessibleDescription: string?,
	Disabled: boolean?,
	ReadOnly: boolean?,
	MultiLine: boolean?,
	TextDirection: string?,
	TextLanguage: string?,
}

local function previous(text: string, at: number): number
	if at <= 0 then
		return 0
	end
	local start = utf8.offset(text, -1, at + 1)
	return if start then start - 1 else 0
end

local function following(text: string, at: number): number
	if at >= #text then
		return #text
	end
	local start = utf8.offset(text, 2, at + 1)
	return if start then start - 1 else #text
end

local function classOf(text: string, index: number): string
	local byte = string.byte(text, index)
	if byte == nil then
		return "none"
	elseif byte == 10 or byte == 13 then
		return "break"
	elseif byte == 32 or byte == 9 then
		return "space"
	elseif byte >= 128 or string.match(string.char(byte), "[%w_]") then
		return "word"
	elseif
		byte == 39
		and string.match(string.sub(text, index - 1, index - 1), "%a")
		and string.match(string.sub(text, index + 1, index + 1), "%a")
	then
		return "word"
	end
	return "punctuation"
end

local function wordLeft(text: string, at: number): number
	while at > 0 and classOf(text, previous(text, at) + 1) ~= "word" do
		at = previous(text, at)
	end
	while at > 0 and classOf(text, previous(text, at) + 1) == "word" do
		at = previous(text, at)
	end
	return at
end

local function wordRight(text: string, at: number): number
	while at < #text and classOf(text, at + 1) ~= "word" do
		at = following(text, at)
	end
	while at < #text and classOf(text, at + 1) == "word" do
		at = following(text, at)
	end
	return at
end

local function wordAt(text: string, at: number): (number, number)
	if text == "" then
		return 0, 0
	end
	local pick = if at < #text then at else previous(text, at)
	if
		classOf(text, pick + 1) ~= "word"
		and at > 0
		and classOf(text, previous(text, at) + 1) == "word"
	then
		pick = previous(text, at)
	end
	local class = classOf(text, pick + 1)
	if class == "break" then
		return at, at
	end
	local first, last = pick, following(text, pick)
	while first > 0 and classOf(text, previous(text, first) + 1) == class do
		first = previous(text, first)
	end
	while last < #text and classOf(text, last + 1) == class do
		last = following(text, last)
	end
	return first, last
end

local function paragraphAt(text: string, at: number): (number, number)
	local first = at
	while first > 0 and string.byte(text, first) ~= 10 do
		first -= 1
	end
	local found = string.find(text, "\n", at + 1, true)
	return first, if found then found - 1 else #text
end

local function clipboardText(): string?
	if not (Clover and Clover.clipboard) then
		return nil
	end
	local ok, text = pcall(Clover.clipboard.getText)
	return if ok then text else nil
end

local function setClipboard(text: string)
	if not (Clover and Clover.clipboard) then
		return
	end
	pcall(Clover.clipboard.setText, text)
end

local function TextBox(scope: any, props: Props)
	local value = props.Value
	local textSize = props.TextSize or 15
	local lineHeight = textSize * 1.3
	local padding = props.PaddingX or 12

	local multiLine = props.MultiLine == true
	local caret = scope:Value(#peek(value))
	local anchor = scope:Value(#peek(value))
	local composing = scope:Value("")
	local focused = props.Focused or scope:Value(false)
	local dragging = false
	local viewport = scope:Value({ X = 0, Y = 0 })
	local scrollX = scope:Value(0)
	local scrollY = scope:Value(0)
	local preferredX: number? = nil
	local caretOn = scope:Value(true)
	local undoStack: { any } = {}
	local redoStack: { any } = {}

	local function styleFor(text: string)
		return Text.style({
			Text = text,
			TextSize = textSize,
			FontFace = props.FontFace,
			FontWeight = props.FontWeight,
			TextWrapped = multiLine,
			TextDirection = props.TextDirection,
			TextLanguage = props.TextLanguage,
		})
	end

	local function wrapWidth(use: any?): number?
		if not multiLine then
			return nil
		end
		local size = if use then use(viewport) else peek(viewport)
		local w = size.X - padding * 2
		return if w > 0 then w else nil
	end

	local displayed = scope:Computed(function(use)
		local text, at, pending = use(value), use(caret), use(composing)
		return string.sub(text, 1, at) .. pending .. string.sub(text, at + 1)
	end)

	local mask = props.Mask

	local function masked(text: string): string
		if mask == nil then
			return text
		end
		return string.rep(mask, utf8.len(text) or #text)
	end

	local function xOf(text: string, offset: number): number
		if mask == nil then
			return Text.caretX(styleFor(text), offset)
		end
		local before = utf8.len(string.sub(text, 1, offset)) or offset
		return Text.caretX(styleFor(masked(text)), before * #mask)
	end

	local caretX = scope:Computed(function(use)
		if multiLine then
			local x = Text.caretPosition(
				styleFor(use(displayed)),
				use(caret) + #use(composing),
				wrapWidth(use)
			)
			return x
		end
		return xOf(use(displayed), use(caret) + #use(composing))
	end)

	local caretY = scope:Computed(function(use)
		if not multiLine then
			return 0
		end
		local _, y = Text.caretPosition(
			styleFor(use(displayed)),
			use(caret) + #use(composing),
			wrapWidth(use)
		)
		return y
	end)

	local function reveal()
		local text = peek(displayed)
		if multiLine then
			local _, y =
				Text.caretPosition(styleFor(text), peek(caret) + #peek(composing), wrapWidth())
			local viewH = peek(viewport).Y - padding * 2
			if viewH <= 0 then
				return
			end
			local sy = peek(scrollY)
			if y + lineHeight - sy > viewH then
				scrollY:set(y + lineHeight - viewH)
			elseif y - sy < 0 then
				scrollY:set(y)
			end
			return
		end
		local x = xOf(text, peek(caret) + #peek(composing))
		local view = peek(viewport).X - padding * 2
		if view <= 0 then
			return
		end
		local shift = peek(scrollX)
		if xOf(text, #text) <= view then
			if shift ~= 0 then
				scrollX:set(0)
			end
			return
		end
		if x - shift > view then
			scrollX:set(x - view)
		elseif x - shift < 0 then
			scrollX:set(x)
		end
	end

	table.insert(
		scope,
		scope:Observer(value):onChange(function()
			local text = peek(value)
			local length = #text
			local at, from = peek(caret), peek(anchor)
			if at > length then
				at = length
				caret:set(at)
			end
			if from > length then
				from = length
				anchor:set(from)
			end
			while
				from > 0
				and from < length
				and (string.byte(text, from + 1) or 0) >= 128
				and (string.byte(text, from + 1) or 0) < 192
			do
				from -= 1
				anchor:set(from)
			end
			while
				at > 0
				and at < length
				and (string.byte(text, at + 1) or 0) >= 128
				and (string.byte(text, at + 1) or 0) < 192
			do
				at -= 1
				caret:set(at)
			end
			reveal()
		end)
	)

	local function setCaret(at: number, extend: boolean)
		local text = peek(value)
		at = math.clamp(at, 0, #text)
		caret:set(at)
		if not extend then
			anchor:set(at)
		end
		caretOn:set(true)
		reveal()
	end

	local function selection(): (number, number)
		local a, b = peek(anchor), peek(caret)
		return math.min(a, b), math.max(a, b)
	end

	local function remember()
		table.insert(undoStack, { Text = peek(value), Caret = peek(caret), Anchor = peek(anchor) })
		if #undoStack > UNDO_LIMIT then
			table.remove(undoStack, 1)
		end
		table.clear(redoStack)
	end

	local function commit(text: string, at: number)
		if text ~= peek(value) then
			value:set(text)
			if props.OnChanged then
				props.OnChanged(text)
			end
		end
		caret:set(at)
		anchor:set(at)
		caretOn:set(true)
		reveal()
	end

	local function replace(first: number, last: number, insert: string)
		remember()
		local text = peek(value)
		commit(string.sub(text, 1, first) .. insert .. string.sub(text, last + 1), first + #insert)
	end

	local function deleteSelection(): boolean
		local first, last = selection()
		if first == last then
			return false
		end
		replace(first, last, "")
		return true
	end

	local function restore(from: { any }, to: { any })
		local state = table.remove(from)
		if state == nil then
			return
		end
		table.insert(to, { Text = peek(value), Caret = peek(caret), Anchor = peek(anchor) })
		value:set(state.Text)
		if props.OnChanged then
			props.OnChanged(state.Text)
		end
		caret:set(state.Caret)
		anchor:set(state.Anchor)
		reveal()
	end

	local function offsetAt(event: any): number
		if multiLine then
			local x = event.LocalX - padding + peek(scrollX)
			local y = event.LocalY - padding + peek(scrollY)
			return Text.caretAtPoint(styleFor(peek(value)), x, y, wrapWidth())
		end
		local x = event.LocalX - padding + peek(scrollX)
		if mask == nil then
			return Text.caretAt(styleFor(peek(value)), x)
		end
		local text = peek(value)
		local characters = Text.caretAt(styleFor(masked(text)), x) // #mask
		local byte = utf8.offset(text, characters + 1)
		return if byte then byte - 1 else #text
	end

	local function lineEdge(at: number, side: number): number
		local text = peek(value)
		if not multiLine then
			return if side < 0 then 0 else #text
		end
		if at >= #text and string.sub(text, -1) == "\n" then
			return #text
		end
		local style, width = styleFor(text), wrapWidth()
		local _, y = Text.caretPosition(style, at, width)
		local edge = Text.caretAtPoint(style, side * FAR, y + lineHeight / 2, width)
		if side > 0 then
			-- A line's last offset can be drawn at the start of the next one.
			while edge > at do
				local _, there = Text.caretPosition(style, edge, width)
				if there <= y then
					break
				end
				edge = previous(text, edge)
			end
		end
		return edge
	end

	local function unit(at: number, count: number): (number, number)
		local text = peek(value)
		if count < 2 then
			return at, at
		elseif mask ~= nil or (count > 2 and not multiLine) then
			return 0, #text
		elseif count == 2 then
			return wordAt(text, at)
		end
		return paragraphAt(text, at)
	end

	local clicks = 0
	local clickedAt, clickedX, clickedY = -math.huge, 0, 0
	local held = { First = 0, Last = 0 }

	local function dragTo(at: number)
		if clicks < 2 then
			setCaret(at, true)
			return
		end
		local first, last = unit(at, clicks)
		local backwards = at < held.First
		anchor:set(if backwards then held.Last else held.First)
		caret:set(if backwards then math.min(first, held.First) else math.max(last, held.Last))
		reveal()
	end

	local function openMenu(event: any)
		if props.Disabled then
			return
		end
		local at = offsetAt(event)
		local first, last = selection()
		event:Focus()
		if first == last or at < first or at > last then
			first, last = unit(at, 2)
			anchor:set(first)
			caret:set(last)
		end
		local copyable = first ~= last and mask == nil
		local editable = props.ReadOnly ~= true
		local platform = Clover.system and Clover.system.Platform
		local touch = platform == "android" or platform == "ios"
		local shown = System.showContextMenu({
			{ Role = "Cut", Enabled = copyable and editable },
			{ Role = "Copy", Enabled = copyable },
			{ Role = "Paste", Enabled = editable },
			{ Separator = true },
			{ Role = "SelectAll" },
		}, if touch then event.X else nil, if touch then event.Y else nil)
		if shown then
			event:PreventDefault()
			event:StopPropagation()
		end
	end

	local function onKey(event: any)
		local modifiers = event.Modifiers or {}
		local command = modifiers.Ctrl or modifiers.Meta
		local shift = modifiers.Shift
		local key = event.Key
		local text = peek(value)
		local first, last = selection()

		if command then
			local lower = string.lower(key)
			if lower == "a" then
				anchor:set(0)
				caret:set(#text)
				reveal()
			elseif lower == "c" or lower == "x" then
				if first ~= last and mask == nil then
					setClipboard(string.sub(text, first + 1, last))
					if lower == "x" then
						deleteSelection()
					end
				end
			elseif lower == "v" then
				local pasted = clipboardText()
				if pasted and pasted ~= "" then
					if not multiLine then
						pasted = string.gsub(pasted, "[\r\n]+", " ")
					end
					replace(first, last, pasted)
				end
			elseif lower == "z" then
				if shift then
					restore(redoStack, undoStack)
				else
					restore(undoStack, redoStack)
				end
			elseif lower == "y" then
				restore(redoStack, undoStack)
			elseif key == "ArrowLeft" then
				setCaret(lineEdge(peek(caret), -1), shift)
			elseif key == "ArrowRight" then
				setCaret(lineEdge(peek(caret), 1), shift)
			elseif key == "ArrowUp" then
				setCaret(0, shift)
			elseif key == "ArrowDown" then
				setCaret(#text, shift)
			elseif key == "Backspace" then
				if not deleteSelection() then
					local at = peek(caret)
					local from = lineEdge(at, -1)
					if at > 0 then
						replace(if from < at then from else previous(text, at), at, "")
					end
				end
			elseif key == "Enter" and multiLine then
				if props.OnSubmit then
					props.OnSubmit(text)
				end
			else
				return
			end
			event:PreventDefault()
			return
		end

		if key == "ArrowUp" and multiLine then
			local at = peek(caret)
			if preferredX == nil then
				local cx = Text.caretPosition(styleFor(text), at, wrapWidth())
				preferredX = cx
			end
			setCaret(Text.moveVertical(styleFor(text), at, -1, preferredX, wrapWidth()), shift)
			event:PreventDefault()
			return
		elseif key == "ArrowDown" and multiLine then
			local at = peek(caret)
			if preferredX == nil then
				local cx = Text.caretPosition(styleFor(text), at, wrapWidth())
				preferredX = cx
			end
			setCaret(Text.moveVertical(styleFor(text), at, 1, preferredX, wrapWidth()), shift)
			event:PreventDefault()
			return
		end
		preferredX = nil

		if key == "ArrowLeft" then
			if modifiers.Alt then
				setCaret(wordLeft(text, peek(caret)), shift)
			elseif first ~= last and not shift then
				setCaret(first, false)
			elseif multiLine or props.TextDirection == "RightToLeft" then
				setCaret(Text.moveVisual(styleFor(text), peek(caret), -1, wrapWidth()), shift)
			else
				setCaret(previous(text, peek(caret)), shift)
			end
		elseif key == "ArrowRight" then
			if modifiers.Alt then
				setCaret(wordRight(text, peek(caret)), shift)
			elseif first ~= last and not shift then
				setCaret(last, false)
			elseif multiLine or props.TextDirection == "RightToLeft" then
				setCaret(Text.moveVisual(styleFor(text), peek(caret), 1, wrapWidth()), shift)
			else
				setCaret(following(text, peek(caret)), shift)
			end
		elseif key == "Home" then
			setCaret(0, shift)
		elseif key == "End" then
			setCaret(#text, shift)
		elseif key == "Backspace" then
			if not deleteSelection() then
				local at = peek(caret)
				if modifiers.Alt then
					replace(wordLeft(text, at), at, "")
				elseif at > 0 then
					replace(previous(text, at), at, "")
				end
			end
		elseif key == "Delete" then
			if not deleteSelection() then
				local at = peek(caret)
				if at < #text then
					replace(
						at,
						if modifiers.Alt then wordRight(text, at) else following(text, at),
						""
					)
				end
			end
		elseif key == "Enter" then
			if multiLine then
				replace(first, last, "\n")
			elseif props.OnSubmit then
				props.OnSubmit(text)
			end
		elseif key == "Escape" then
			if props.OnCancel then
				props.OnCancel()
			end
		else
			return
		end
		event:PreventDefault()
	end

	local selectionRects = scope:Computed(function(use)
		local text = use(value)
		local first, last = math.min(use(anchor), use(caret)), math.max(use(anchor), use(caret))
		use(viewport)
		if not use(focused) or first == last then
			return {}
		end
		local shown = text
		if mask ~= nil then
			first = (utf8.len(string.sub(text, 1, first)) or first) * #mask
			last = (utf8.len(string.sub(text, 1, last)) or last) * #mask
			shown = masked(text)
		end
		local boxes = {}
		for _, rect in Text.selectionRects(styleFor(shown), first, last, wrapWidth()) do
			table.insert(
				boxes,
				Frame({
					Absolute = true,
					Position = { Left = rect.X, Top = rect.Y },
					Size = { math.max(rect.Width, textSize / 4), rect.Height },
					BackgroundColor3 = props.SelectionColor3 or Color3.fromRGB(10, 132, 255),
					BackgroundTransparency = 0.7,
					PointerEvents = "None",
					AccessibleHidden = true,
				})
			)
		end
		return boxes
	end)

	local selectionLayer = Frame({
		Absolute = true,
		Position = { Left = 0, Top = 0 },
		Size = { 0, 0 },
		PointerEvents = "None",
		AccessibleHidden = true,
		[Children] = selectionRects,
	})

	local caretBox = Frame({
		Absolute = true,
		Position = { Left = caretX, Top = caretY },
		Size = { 1.5, lineHeight },
		BackgroundColor3 = props.CaretColor3 or Color3.fromRGB(10, 132, 255),
		BackgroundTransparency = scope:Computed(function(use)
			return if use(focused) and use(caretOn) then 0 else 1
		end),
		PointerEvents = "None",
		AccessibleHidden = true,
	})

	if props.Blink then
		local handle = props.Blink(0.53, function()
			if peek(focused) then
				caretOn:set(not peek(caretOn))
			elseif not peek(caretOn) then
				caretOn:set(true)
			end
		end)
		if type(handle) == "table" and type(handle.cancel) == "function" then
			table.insert(scope, handle.cancel)
		elseif type(handle) == "function" then
			table.insert(scope, handle)
		end
	end

	local textColor = props.TextColor3 or Color3.fromRGB(0, 0, 0)
	local placeholderColor = props.PlaceholderColor3 or Color3.fromRGB(120, 120, 128)

	return Frame({
		Size = props.Size or { "fill", 40 },
		Padding = { if multiLine then padding else 0, padding },
		BackgroundColor3 = props.BackgroundColor3,
		CornerRadius = props.CornerRadius,
		ClipsDescendants = true,
		Layout = { Direction = "Row", AlignItems = if multiLine then "Start" else "Center" },
		Cursor = "text",
		Focusable = props.Disabled ~= true,
		TextInput = props.Disabled ~= true and props.ReadOnly ~= true,
		Role = "TextInput",
		AccessibleLabel = props.AccessibleLabel or props.Placeholder or "Text Input",
		AccessibleDescription = props.AccessibleDescription,
		AccessibleValue = scope:Computed(function(use)
			local text = use(value)
			return if mask ~= nil then masked(text) else text
		end),
		AccessibleState = { Disabled = props.Disabled == true, ReadOnly = props.ReadOnly == true },
		Outline = scope:Computed(function(use)
			return use(if use(focused) then props.FocusOutline or props.Outline else props.Outline)
		end),
		[Out("AbsoluteSize")] = viewport,
		[OnEvent("Focus")] = function()
			focused:set(true)
			caretOn:set(true)
			if props.OnFocus then
				props.OnFocus()
			end
		end,
		[OnEvent("Blur")] = function()
			focused:set(false)
			composing:set("")
			if props.OnBlur then
				props.OnBlur()
			end
		end,
		[OnEvent("PointerDown")] = function(event)
			if props.Disabled == true or event.Button ~= 1 then
				return
			end
			event:Capture()
			dragging = true
			preferredX = nil
			local now = event.Time or 0
			local again = now - clickedAt <= MULTI_CLICK_TIME
				and math.abs(event.X - clickedX) <= MULTI_CLICK_DISTANCE
				and math.abs(event.Y - clickedY) <= MULTI_CLICK_DISTANCE
			clicks = if again then clicks % 3 + 1 else 1
			clickedAt, clickedX, clickedY = now, event.X, event.Y
			local at = offsetAt(event)
			if clicks == 1 then
				setCaret(at, event.Modifiers ~= nil and event.Modifiers.Shift == true)
				return
			end
			held.First, held.Last = unit(at, clicks)
			anchor:set(held.First)
			caret:set(held.Last)
			caretOn:set(true)
			reveal()
		end,
		[OnEvent("PointerMove")] = function(event)
			if dragging then
				dragTo(offsetAt(event))
			end
		end,
		[OnEvent("PointerUp")] = function()
			dragging = false
		end,
		[OnEvent("PointerCancel")] = function()
			dragging = false
		end,
		[OnEvent("ContextMenu")] = openMenu,
		[OnEvent("TextInput")] = function(event)
			if props.Disabled == true or props.ReadOnly == true then
				return
			end
			composing:set("")
			local text = string.gsub(event.Text or "", "[%c]", "")
			if text == "" then
				return
			end
			local first, last = selection()
			replace(first, last, text)
		end,
		[OnEvent("Composition")] = function(event)
			if props.Disabled == true or props.ReadOnly == true then
				return
			end
			if event.Text ~= "" then
				local first, last = selection()
				if first ~= last then
					replace(first, last, "")
				end
			end
			composing:set(event.Text or "")
			reveal()
		end,
		[OnEvent("KeyDown")] = onKey,
		[Children] = {
			Frame({
				Size = if multiLine then { "fill", "auto" } else { "auto", lineHeight },
				ScrollOffset = scope:Computed(function(use)
					return { X = use(scrollX), Y = use(scrollY) }
				end),
				Layout = { Direction = "Row", AlignItems = if multiLine then "Start" else "Center" },
				[Children] = {
					selectionLayer,
					TextElement({
						Text = if mask == nil
							then displayed
							else scope:Computed(function(use)
								return masked(use(displayed))
							end),
						TextSize = textSize,
						FontFace = props.FontFace,
						FontWeight = props.FontWeight,
						TextColor3 = textColor,
						TextWrapped = multiLine,
						TextDirection = props.TextDirection,
						TextLanguage = props.TextLanguage,
						PointerEvents = "None",
						AccessibleHidden = true,
					}),
					TextElement({
						Text = props.Placeholder or "",
						TextSize = textSize,
						FontFace = props.FontFace,
						FontWeight = props.FontWeight,
						TextColor3 = placeholderColor,
						TextWrapped = false,
						Absolute = true,
						Position = { Left = 0, Top = 0 },
						TextTransparency = scope:Computed(function(use)
							return if use(displayed) == "" then 0 else 1
						end),
						PointerEvents = "None",
						AccessibleHidden = true,
					}),
					caretBox,
				},
			}),
		},
	})
end

return TextBox
