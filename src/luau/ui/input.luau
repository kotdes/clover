local Events = require("./events")
local Graph = require("../state/graph")
local Frames = require("./frames")

local DOUBLE_CLICK_TIME = 0.4
local DOUBLE_CLICK_DISTANCE = 5

local Input = {}

local Event = {}
Event.__index = Event

function Event.StopPropagation(self: any)
	self.Stopped = true
end

function Event.PreventDefault(self: any)
	self.DefaultPrevented = true
end

function Event.Capture(self: any)
	local manager = self._manager
	if self._item and self.Button then
		manager.captured = self._item
	end
end

function Event.Release(self: any)
	local manager = self._manager
	if manager.captured == self._item then
		manager.captured = nil
	end
end

function Event.Focus(self: any)
	if self._item then
		self._manager:setFocus(self._item)
	end
end

local function report(message: string)
	Graph.report(message)
end

local function chainOf(item: any): { any }
	local chain = {}
	local current = item
	while current do
		table.insert(chain, current)
		current = current.parent
	end
	return chain
end

local function contains(chain: { any }, item: any): boolean
	for _, entry in chain do
		if entry == item then
			return true
		end
	end
	return false
end

local function toLocal(hit: any, x: number, y: number): (number, number)
	local m = hit.Matrix
	if m == nil then
		return x, y
	end
	local det = m[1] * m[4] - m[2] * m[3]
	if math.abs(det) < 1e-9 then
		return math.huge, math.huge
	end
	local dx, dy = x - m[5], y - m[6]
	return (m[4] * dx - m[3] * dy) / det, (-m[2] * dx + m[1] * dy) / det
end

local function insideRounded(hit: any, screenX: number, screenY: number): boolean
	if hit.Clip then
		local clip = hit.Clip
		if screenX < clip[1] or screenY < clip[2] or screenX >= clip[3] or screenY >= clip[4] then
			return false
		end
	end
	local x, y = toLocal(hit, screenX, screenY)
	if x < hit.X or y < hit.Y or x >= hit.X + hit.Width or y >= hit.Y + hit.Height then
		return false
	end
	local radii = hit.Radii
	local left, top = x - hit.X, y - hit.Y
	local right, bottom = hit.Width - left, hit.Height - top
	local function outside(radius: number, dx: number, dy: number): boolean
		if radius <= 0 or dx >= radius or dy >= radius then
			return false
		end
		local ox, oy = radius - dx, radius - dy
		return ox * ox + oy * oy > radius * radius
	end
	if outside(radii[1], left, top) then
		return false
	elseif outside(radii[2], right, top) then
		return false
	elseif outside(radii[3], right, bottom) then
		return false
	elseif outside(radii[4], left, bottom) then
		return false
	end
	return true
end

Input.insideRounded = insideRounded

local function hostCall(group: string, method: string, ...: any)
	local host = Clover
	if host and host[group] and host[group][method] then
		host[group][method](...)
	end
end

function Input.new(scene: any): any
	local self: any = {
		scene = scene,
		pointerX = nil,
		pointerY = nil,
		buttons = 0,
		hover = {},
		pressed = {},
		captured = nil,
		focused = nil,
		focusTrap = nil,
		lastClick = nil,
		modifiers = { Shift = false, Ctrl = false, Alt = false, Meta = false },
		cursorApplied = "default",
		imeApplied = "",
		listeners = {},
		lookup = {},
	}

	function self.prepare(manager: any)
		table.clear(manager.lookup)
		for _, hit in manager.scene.hits do
			manager.lookup[hit.Item] = hit
		end
	end

	function self.hitTest(manager: any, x: number, y: number): any?
		local hits = manager.scene.hits
		for index = #hits, 1, -1 do
			local hit = hits[index]
			if hit.Target and insideRounded(hit, x, y) then
				return hit.Item
			end
		end
		return nil
	end

	local function newEvent(manager: any, kind: string, fields: { [string]: any }): any
		local event = setmetatable({
			Kind = kind,
			X = manager.pointerX,
			Y = manager.pointerY,
			Buttons = manager.buttons,
			Modifiers = manager.modifiers,
			Stopped = false,
			DefaultPrevented = false,
			_manager = manager,
		}, Event)
		for key, value in fields do
			event[key] = value
		end
		if kind == "PointerDown" or kind == "PointerUp" or kind == "PointerMove" then
			event.UserInputType = if kind == "PointerMove"
				then "MouseMovement"
				else `MouseButton{event.Button or 1}`
			event.UserInputState = if kind == "PointerDown"
				then "Begin"
				elseif kind == "PointerUp" then "End"
				else "Change"
		elseif kind == "KeyDown" or kind == "KeyUp" then
			event.UserInputType = "Keyboard"
			event.UserInputState = if kind == "KeyDown" then "Begin" else "End"
			event.KeyCode = event.Code
		elseif kind == "Scroll" then
			event.UserInputType = "MouseWheel"
			event.UserInputState = "Change"
		end
		return event
	end

	local function fire(manager: any, kind: string, chain: { any }, fields: { [string]: any }): any
		local event = newEvent(manager, kind, fields)
		event.Target = if chain[1] then chain[1].element else nil
		local names = Events.namesFor(kind, event.Button)
		local bubbles = Events.Bubbles[kind] ~= false
		for _, item in chain do
			event._item = item
			event.CurrentTarget = item.element
			local hit = manager.lookup[item]
			if hit and event.X then
				local localX, localY = toLocal(hit, event.X, event.Y)
				event.LocalX = localX - hit.X
				event.LocalY = localY - hit.Y
			elseif event.X then
				event.LocalX = nil
				event.LocalY = nil
			end
			local handlers = item.element.Handlers
			for _, name in names do
				local handler = handlers[name]
				if handler then
					local ok, message = pcall(handler, event)
					if not ok then
						report(`error in a {name} handler: {message}`)
					end
				end
			end
			if event.Stopped or not bubbles then
				break
			end
		end
		return event
	end

	local function toListeners(manager: any, kind: string, event: any)
		if event.Stopped then
			return
		end
		local list = manager.listeners[kind]
		if list then
			for _, entry in table.clone(list) do
				local ok, message = pcall(entry.Callback, event)
				if not ok then
					report(`error in an app-level {kind} handler: {message}`)
				end
			end
		end
	end

	function self.on(manager: any, kind: string, callback: (any) -> ()): () -> ()
		local list = manager.listeners[kind]
		if list == nil then
			list = {}
			manager.listeners[kind] = list
		end
		local entry = { Callback = callback }
		table.insert(list, entry)
		return function()
			local index = table.find(list, entry)
			if index then
				table.remove(list, index)
			end
		end
	end

	function self.setFocus(manager: any, item: any?)
		if manager.focused == item then
			return
		end
		local old = manager.focused
		manager.focused = item
		if old then
			fire(manager, "Blur", { old }, {})
		end
		if item then
			fire(manager, "Focus", { item }, {})
		end
	end

	function self.focus(manager: any, target: any): boolean
		manager:prepare()
		for _, hit in manager.scene.hits do
			if hit.Item == target or hit.Item.element == target then
				manager:setFocus(hit.Item)
				return true
			end
		end
		return false
	end

	function self.blur(manager: any)
		manager:setFocus(nil)
	end

	function self.focusedElement(manager: any): any?
		return if manager.focused then manager.focused.element else nil
	end

	local function isDisabled(item: any): boolean
		return item.spec.AccessibleState ~= nil and item.spec.AccessibleState.Disabled == true
	end

	local function isDescendantOf(item: any, root: any): boolean
		local current = item
		while current do
			if current == root then
				return true
			end
			current = current.parent
		end
		return false
	end

	local function resolveTrapItem(manager: any): any?
		local trap = manager.focusTrap
		if trap == nil then
			return nil
		end
		for _, hit in manager.scene.hits do
			if hit.Item == trap or hit.Item.element == trap then
				return hit.Item
			end
		end
		local function findInTree(item: any): any?
			if item == nil then
				return nil
			end
			if item == trap or item.element == trap then
				return item
			end
			for _, child in item.children do
				local found = findInTree(child)
				if found then
					return found
				end
			end
			return nil
		end
		if manager.scene.rootItem then
			return findInTree(manager.scene.rootItem())
		end
		return nil
	end

	local function focusables(manager: any): { any }
		local trapRoot = resolveTrapItem(manager)
		local list = {}
		local order: { [any]: number } = {}
		for _, hit in manager.scene.hits do
			local item = hit.Item
			local tabIndex = item.spec.TabIndex
			if
				item.spec.Focusable == true
				and not isDisabled(item)
				and (tabIndex == nil or tabIndex >= 0)
				and (trapRoot == nil or isDescendantOf(item, trapRoot))
			then
				table.insert(list, item)
				order[item] = #list
			end
		end
		table.sort(list, function(a, b)
			local ta = a.spec.TabIndex
			local tb = b.spec.TabIndex
			local pa = if ta ~= nil and ta > 0 then ta else math.huge
			local pb = if tb ~= nil and tb > 0 then tb else math.huge
			if pa ~= pb then
				return pa < pb
			end
			return order[a] < order[b]
		end)
		return list
	end

	function self.setFocusTrap(manager: any, target: any?)
		manager.focusTrap = target
	end

	function self.activate(manager: any, item: any)
		if item == nil or isDisabled(item) then
			return
		end
		fire(
			manager,
			"Click",
			chainOf(item),
			{ Button = 1, ClickCount = 1, Source = "Accessibility", Time = 0 }
		)
	end

	function self.sendKey(manager: any, item: any, key: string, code: string?)
		if item == nil or isDisabled(item) then
			return
		end
		local chain = chainOf(item)
		fire(manager, "KeyDown", chain, { Key = key, Code = code or key, Repeat = false, Time = 0 })
		fire(manager, "KeyUp", chain, { Key = key, Code = code or key, Repeat = false, Time = 0 })
	end

	local function moveFocus(manager: any, backwards: boolean)
		local list = focusables(manager)
		if #list == 0 then
			return
		end
		local index = table.find(list, manager.focused)
		local nextIndex
		if index == nil then
			nextIndex = if backwards then #list else 1
		elseif backwards then
			nextIndex = (index - 2) % #list + 1
		else
			nextIndex = index % #list + 1
		end
		manager:setFocus(list[nextIndex])
	end

	local function updateHover(manager: any, fields: { [string]: any })
		local target = manager.captured
		if target == nil and manager.pointerX then
			target = manager:hitTest(manager.pointerX, manager.pointerY)
		end
		local chain = if target then chainOf(target) else {}
		local old = manager.hover
		for _, item in old do
			if not contains(chain, item) and item.element then
				fire(manager, "PointerLeave", { item }, fields)
			end
		end
		for index = #chain, 1, -1 do
			if not contains(old, chain[index]) then
				fire(manager, "PointerEnter", { chain[index] }, fields)
			end
		end
		manager.hover = chain
	end

	local function setModifiers(manager: any, modifiers: any?)
		if modifiers then
			manager.modifiers = {
				Shift = modifiers.Shift == true,
				Ctrl = modifiers.Ctrl == true,
				Alt = modifiers.Alt == true,
				Meta = modifiers.Meta == true,
			}
		end
	end

	local function onMove(manager: any, event: any)
		manager.pointerX, manager.pointerY = event.X, event.Y
		manager.buttons = event.Buttons or manager.buttons
		updateHover(manager, { Time = event.Time })
		local chain = manager.hover
		if #chain > 0 then
			fire(manager, "PointerMove", chain, { Time = event.Time })
		end
	end

	local function onDown(manager: any, event: any)
		manager.pointerX, manager.pointerY = event.X, event.Y
		local button = event.Button or 1
		manager.buttons = event.Buttons or bit32.bor(manager.buttons, bit32.lshift(1, button - 1))
		updateHover(manager, { Time = event.Time })
		local target = manager.captured or manager:hitTest(event.X, event.Y)
		local chain = if target then chainOf(target) else {}
		manager.pressed[button] = { Item = target, Chain = chain, X = event.X, Y = event.Y }
		local fired
		if #chain > 0 then
			fired = fire(manager, "PointerDown", chain, { Button = button, Time = event.Time })
		end
		toListeners(
			manager,
			"PointerDown",
			fired or newEvent(manager, "PointerDown", { Button = button })
		)
		if button == 1 and not (fired and fired.DefaultPrevented) then
			local focusTarget = nil
			for _, item in chain do
				if item.spec.Focusable == true and not isDisabled(item) then
					focusTarget = item
					break
				end
			end
			manager:setFocus(focusTarget)
		end
	end

	local function onUp(manager: any, event: any)
		manager.pointerX, manager.pointerY = event.X, event.Y
		local button = event.Button or 1
		manager.buttons = event.Buttons
			or bit32.band(manager.buttons, bit32.bnot(bit32.lshift(1, button - 1)))
		local captured = manager.captured
		local target = captured or manager:hitTest(event.X, event.Y)
		local chain = if target then chainOf(target) else {}
		local down = manager.pressed[button]
		manager.pressed[button] = nil

		local fired
		if #chain > 0 then
			fired = fire(manager, "PointerUp", chain, { Button = button, Time = event.Time })
		end
		toListeners(
			manager,
			"PointerUp",
			fired or newEvent(manager, "PointerUp", { Button = button })
		)

		local clickItem = nil
		if down and down.Item then
			if captured then
				local hit = manager.lookup[captured]
				if hit and insideRounded(hit, event.X, event.Y) then
					clickItem = captured
				end
			else
				local upChain = if target then chainOf(target) else {}
				for _, item in down.Chain do
					if contains(upChain, item) then
						clickItem = item
						break
					end
				end
			end
		end
		manager.captured = nil
		if clickItem and not (fired and fired.DefaultPrevented) then
			if button == 1 then
				local last = manager.lastClick
				local now = event.Time or 0
				local count = 1
				if
					last
					and last.Item == clickItem
					and now - last.Time <= DOUBLE_CLICK_TIME
					and math.abs(event.X - last.X) <= DOUBLE_CLICK_DISTANCE
					and math.abs(event.Y - last.Y) <= DOUBLE_CLICK_DISTANCE
				then
					count = last.Count + 1
				end
				manager.lastClick = {
					Item = clickItem,
					Time = event.Time or 0,
					X = event.X,
					Y = event.Y,
					Count = count,
				}
				local clickChain = chainOf(clickItem)
				fire(
					manager,
					"Click",
					clickChain,
					{ Button = 1, ClickCount = count, Time = event.Time }
				)
				if count == 2 then
					fire(
						manager,
						"DoubleClick",
						clickChain,
						{ Button = 1, ClickCount = count, Time = event.Time }
					)
				end
			elseif button == 2 then
				fire(manager, "ContextMenu", chainOf(clickItem), { Button = 2, Time = event.Time })
			end
		end
		updateHover(manager, { Time = event.Time })
	end

	local function onLeave(manager: any, event: any)
		if manager.captured then
			return
		end
		manager.pointerX, manager.pointerY = nil, nil
		for _, item in manager.hover do
			fire(manager, "PointerLeave", { item }, { Time = event.Time })
		end
		manager.hover = {}
	end

	local function onScroll(manager: any, event: any)
		if event.X then
			manager.pointerX, manager.pointerY = event.X, event.Y
		end
		if manager.pointerX == nil then
			return
		end
		local target = manager.captured or manager:hitTest(manager.pointerX, manager.pointerY)
		local fired
		if target then
			fired = fire(manager, "Scroll", chainOf(target), {
				DeltaX = event.DeltaX or 0,
				DeltaY = event.DeltaY or 0,
				Unit = event.Unit,
				Time = event.Time,
			})
		end
		toListeners(
			manager,
			"Scroll",
			fired or newEvent(manager, "Scroll", { DeltaX = event.DeltaX, DeltaY = event.DeltaY })
		)
	end

	local TOUCH_SLOP = 8
	local LONG_PRESS = 0.5
	local FLING_SPEED = 80

	local function fireAt(manager: any, kind: string, x: number, y: number, fields: { [string]: any })
		manager.pointerX, manager.pointerY = x, y
		local target = manager:hitTest(x, y)
		if target then
			fire(manager, kind, chainOf(target), fields)
		end
	end

	local function canDrag(manager: any, x: number, y: number): boolean
		local target = manager:hitTest(x, y)
		for _, item in if target then chainOf(target) else {} do
			local handlers = item.element.Handlers
			if handlers.PointerMove or handlers.MouseMoved then
				return true
			end
		end
		return false
	end

	local function press(manager: any, x: number, y: number, button: number, time: number)
		onMove(manager, { X = x, Y = y, Time = time })
		onDown(manager, { X = x, Y = y, Button = button, Time = time })
	end

	local function release(manager: any, x: number, y: number, button: number, time: number)
		onUp(manager, { X = x, Y = y, Button = button, Time = time })
	end

	local function onTouch(manager: any, event: any)
		local x, y, time = event.X, event.Y, event.Time or 0
		if event.Phase == "Start" then
			local started = { X = x, Y = y, LastX = x, LastY = y, Time = time, LastTime = time, Speed = 0 }
			manager.touch = started
			fireAt(manager, "Fling", x, y, { DeltaY = 0, Time = time })
			Frames.after(LONG_PRESS, function()
				if manager.touch == started and started.Mode == nil then
					started.Mode = "held"
					local at = time + LONG_PRESS
					press(manager, x, y, 2, at)
					release(manager, x, y, 2, at)
				end
			end)
			return
		end
		local touch = manager.touch
		if touch == nil then
			return
		end

		if event.Phase == "Move" then
			local dx, dy = x - touch.X, y - touch.Y
			if touch.Mode == nil and dx * dx + dy * dy >= TOUCH_SLOP * TOUCH_SLOP then
				if math.abs(dx) > math.abs(dy) and canDrag(manager, touch.X, touch.Y) then
					touch.Mode = "drag"
					press(manager, touch.X, touch.Y, 1, time)
				else
					touch.Mode = "scroll"
				end
			end
			if touch.Mode == "drag" then
				onMove(manager, { X = x, Y = y, Time = time })
			elseif touch.Mode == "scroll" then
				local moved = touch.LastY - y
				fireAt(manager, "Scroll", touch.X, touch.Y, {
					DeltaX = touch.LastX - x,
					DeltaY = moved,
					Unit = "Touch",
					Time = time,
				})
				local elapsed = time - touch.LastTime
				if elapsed > 0 then
					touch.Speed = touch.Speed * 0.3 + moved / elapsed * 0.7
				end
				touch.LastX, touch.LastY, touch.LastTime = x, y, time
			end
			return
		end

		manager.touch = nil
		local cancelled = event.Phase == "Cancel"
		if touch.Mode == "drag" then
			release(manager, x, y, 1, time)
		elseif touch.Mode == "scroll" then
			if not cancelled and time - touch.LastTime < 0.1 and math.abs(touch.Speed) > FLING_SPEED then
				fireAt(manager, "Fling", touch.X, touch.Y, { DeltaY = touch.Speed, Time = time })
			end
		elseif touch.Mode == nil and not cancelled then
			local button = if time - touch.Time >= LONG_PRESS then 2 else 1
			press(manager, x, y, button, time)
			release(manager, x, y, button, time)
		end
		onLeave(manager, { Time = time })
	end

	local function onPinch(manager: any, event: any)
		if event.X then
			manager.pointerX, manager.pointerY = event.X, event.Y
		end
		if manager.pointerX == nil then
			return
		end
		local target = manager.captured or manager:hitTest(manager.pointerX, manager.pointerY)
		local fired
		if target then
			fired = fire(manager, "Pinch", chainOf(target), { Delta = event.Delta or 0, Time = event.Time })
		end
		toListeners(manager, "Pinch", fired or newEvent(manager, "Pinch", { Delta = event.Delta }))
	end

	local function onKey(manager: any, event: any, kind: string)
		local chain = if manager.focused then chainOf(manager.focused) else {}
		local fields = {
			Key = event.Key,
			Code = event.Code,
			Repeat = event.Repeat == true,
			Time = event.Time,
		}
		local fired
		if #chain > 0 then
			fired = fire(manager, kind, chain, fields)
		else
			fired = newEvent(manager, kind, fields)
		end
		toListeners(manager, kind, fired)
		if kind == "KeyDown" and not fired.DefaultPrevented then
			if event.Key == "Tab" then
				moveFocus(manager, manager.modifiers.Shift)
			elseif
				(event.Key == "Enter" or event.Key == " ")
				and not event.Repeat
				and manager.focused
				and not isDisabled(manager.focused)
			then
				fire(
					manager,
					"Click",
					chainOf(manager.focused),
					{ Button = 1, ClickCount = 1, Source = "Keyboard", Time = event.Time }
				)
			end
		end
	end

	local function onText(manager: any, event: any, kind: string)
		local chain = if manager.focused then chainOf(manager.focused) else {}
		local fields = {
			Text = event.Text,
			CursorStart = event.CursorStart,
			CursorEnd = event.CursorEnd,
			Time = event.Time,
		}
		local fired
		if #chain > 0 then
			fired = fire(manager, kind, chain, fields)
		else
			fired = newEvent(manager, kind, fields)
		end
		toListeners(manager, kind, fired)
	end

	local function onWindowFocus(manager: any, event: any)
		if event.Focused then
			return
		end
		local cancelled = {}
		if manager.captured then
			cancelled[manager.captured] = true
		end
		for _, press in manager.pressed do
			if press.Item then
				cancelled[press.Item] = true
			end
		end
		for item in cancelled do
			fire(manager, "PointerCancel", chainOf(item), { Time = event.Time })
		end
		manager.captured = nil
		manager.pressed = {}
		manager.buttons = 0
	end

	function self.dispatch(manager: any, events: { any })
		manager:prepare()
		for _, event in events do
			setModifiers(manager, event.Modifiers)
			local kind = event.Kind
			if kind == "PointerMove" then
				onMove(manager, event)
			elseif kind == "PointerDown" then
				onDown(manager, event)
			elseif kind == "PointerUp" then
				onUp(manager, event)
			elseif kind == "PointerLeave" then
				onLeave(manager, event)
			elseif kind == "Scroll" then
				onScroll(manager, event)
			elseif kind == "Touch" then
				onTouch(manager, event)
			elseif kind == "Pinch" then
				onPinch(manager, event)
			elseif kind == "KeyDown" or kind == "KeyUp" then
				onKey(manager, event, kind)
			elseif kind == "TextInput" or kind == "Composition" then
				onText(manager, event, kind)
			elseif kind == "WindowFocus" then
				onWindowFocus(manager, event)
			elseif kind == "FilesDropped" then
				toListeners(
					manager,
					"FilesDropped",
					newEvent(manager, "FilesDropped", { Paths = event.Paths })
				)
			end
		end
		manager:applyHost()
	end

	function self.cursorName(manager: any): string
		for _, item in manager.hover do
			local cursor = item.spec.Cursor
			if cursor then
				return cursor
			end
		end
		return "default"
	end

	function self.applyHost(manager: any)
		local cursor = manager:cursorName()
		if cursor ~= manager.cursorApplied then
			manager.cursorApplied = cursor
			hostCall("cursor", "set", cursor)
		end

		local item = manager.focused
		local key = ""
		local hit = if item then manager.lookup[item] else nil
		if item and item.spec.TextInput == true and hit then
			key = `{hit.X},{hit.Y},{hit.Width},{hit.Height}`
		end
		if key ~= manager.imeApplied then
			manager.imeApplied = key
			if key == "" then
				hostCall("ime", "set", false)
			else
				hostCall("ime", "set", true, hit.X, hit.Y, hit.Width, hit.Height)
			end
		end
	end

	function self.refresh(manager: any)
		manager:prepare()
		if manager.pointerX then
			updateHover(manager, {})
		end
		if manager.focused and manager.lookup[manager.focused] == nil then
			manager:setFocus(nil)
		end
		manager:applyHost()
	end

	function self.onDiscard(manager: any, item: any)
		local index = table.find(manager.hover, item)
		if index then
			table.remove(manager.hover, index)
		end
		for button, press in manager.pressed do
			if press.Item == item then
				manager.pressed[button] = nil
			else
				local at = table.find(press.Chain, item)
				if at then
					table.remove(press.Chain, at)
				end
			end
		end
		if manager.captured == item then
			manager.captured = nil
		end
		if manager.focused == item then
			manager.focused = nil
		end
		if manager.lastClick and manager.lastClick.Item == item then
			manager.lastClick = nil
		end
	end

	scene.hooks.discard = function(item)
		self:onDiscard(item)
	end

	return self
end

return Input
