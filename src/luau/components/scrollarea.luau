local Color3 = require("../draw/color3")
local Elements = require("../ui/elements")
local Frames = require("../ui/frames")
local State = require("../state/state")

local Frame = Elements.Frame
local Children = Elements.Children
local OnEvent = Elements.OnEvent
local Out = Elements.Out
local peek = State.peek

export type Props = {
	Size: any?,
	Children: { any }?,
	ContentPadding: number?,
	ListPadding: number?,
	ContentInset: number?,
	ContentLayout: string?,
	ScrollBarThickness: number?,
	ScrollBarRailThickness: number?,
	ScrollBarPadding: number?,
	ScrollBarColor: any?,
	ScrollBarActiveColor: any?,
	ScrollBarRailColor: any?,
	ScrollBarRailBackground: boolean?,
	ScrollBarRail: boolean?,
	ScrollBarOverlay: boolean?,
	AutoHideScrollBar: boolean?,
	AutoHideDelay: number?,
	Smooth: boolean?,
	Inertia: boolean?,
	Keyboard: boolean?,
	ClipsDescendants: any?,
	ScrollOffset: any?,
	OnScroll: ((number) -> ())?,
	SpringSpeed: number?,
	SpringDamping: number?,
	Controller: any?,
	RestGutter: number?,
	EdgeFade: number?,
	EdgeFadeColor: any?,
	AccessibleLabel: string?,
}

local function mix(a: any, b: any, amount: number)
	amount = math.clamp(amount, 0, 1)
	return Color3.new(
		a.R + (b.R - a.R) * amount,
		a.G + (b.G - a.G) * amount,
		a.B + (b.B - a.B) * amount
	)
end

local function ScrollArea(scope: any, props: Props)
	local smooth = props.Smooth ~= false
	local inertia = props.Inertia ~= false
	local keyboard = props.Keyboard ~= false
	local railClick = props.ScrollBarRail ~= false
	local showRail = props.ScrollBarRailBackground ~= false
	local autoHide = props.AutoHideScrollBar ~= false
	local overlayBar = props.ScrollBarOverlay == true
	local restGutter = props.RestGutter or 0
	local hideDelay = props.AutoHideDelay or 0.85
	local thumbThickness = props.ScrollBarThickness or 8
	local railThickness = props.ScrollBarRailThickness or 2
	local padX = props.ScrollBarPadding or 6
	local chromeInner = math.max(thumbThickness, railThickness)
	local chromeCross = chromeInner + padX * 2
	local useListLayout = props.ContentLayout ~= "None"
	local contentPad = props.ContentPadding or 16
	local listPad = props.ListPadding or 24
	local padInset = if useListLayout then contentPad + (props.ContentInset or 2) else contentPad
	local springSpeed = props.SpringSpeed or 640
	local springDamping = props.SpringDamping or 20

	local idleColor = props.ScrollBarColor or Color3.fromRGB(209, 209, 214)
	local railIdleColor = props.ScrollBarRailColor or Color3.fromRGB(229, 229, 234)
	local activeColor = props.ScrollBarActiveColor or Color3.fromRGB(17, 17, 20)

	local contentSize = scope:Value({ X = 0, Y = 0 })
	local viewSize = scope:Value({ X = 0, Y = 200 })
	local trackSize = scope:Value({ X = 0, Y = 0 })
	local initial = if type(props.ScrollOffset) == "number"
		then props.ScrollOffset
		else peek(props.ScrollOffset) or 0
	local offset = scope:Value(initial)
	local velocity = scope:Value(0)
	local target = scope:Value(initial)
	local scrollSpring =
		scope:Spring(target, if smooth then springSpeed else springSpeed * 2, springDamping)

	local barVisible = scope:Value(1)
	local barVisibleS = scope:Spring(barVisible, springSpeed * 0.05, 1)
	local hoveringBar = scope:Value(0)
	local hoveringBarS = scope:Spring(hoveringBar, springSpeed, springDamping)
	local draggingBar = scope:Value(0)
	local draggingBarS = scope:Spring(draggingBar, springSpeed * 1.2, springDamping)
	local railPressed = scope:Value(0)
	local railPressedS = scope:Spring(railPressed, springSpeed * 1.4, springDamping)
	local stretch = scope:Value(0)
	local stretchS = scope:Spring(stretch, springSpeed * 0.06, 1)
	local lastActivity = scope:Value(Frames.now())
	local lastEmitted = -1

	local function maxScroll(): number
		return math.max(0, peek(contentSize).Y - peek(viewSize).Y)
	end

	local function bumpActivity()
		lastActivity:set(Frames.now())
		barVisible:set(if maxScroll() > 0.5 then 1 else 0)
	end

	local needsScroll = scope:Computed(function(use)
		return use(contentSize).Y - use(viewSize).Y > 0.5
	end)

	local chromeGutter = scope:Computed(function(use)
		if overlayBar then
			return 0
		end
		return if use(needsScroll) then chromeCross else restGutter
	end)

	local function emitScroll(y: number)
		if props.OnScroll and math.abs(y - lastEmitted) >= 0.5 then
			lastEmitted = y
			props.OnScroll(y)
		end
	end

	local function clampScroll(y: number): number
		return math.clamp(y, 0, maxScroll())
	end

	local function scrollTo(y: number)
		bumpActivity()
		local next = clampScroll(y)
		target:set(next)
		velocity:set(0)
		if not smooth then
			offset:set(next)
			emitScroll(next)
		end
	end

	local function scrollBy(delta: number)
		if maxScroll() <= 0.5 then
			return
		end
		bumpActivity()
		local current = peek(target)
		local max = maxScroll()
		local next = clampScroll(current + delta)
		target:set(next)
		if not smooth then
			offset:set(next)
			emitScroll(next)
		end
		if inertia then
			local v = peek(velocity)
			v += delta * 9 * (1 / (1 + math.abs(v) / 180))
			if next <= 0 then
				velocity:set(math.max(0, v))
			elseif next >= max then
				velocity:set(math.min(0, v))
			else
				velocity:set(math.clamp(v, -280, 280))
			end
		end
	end

	if smooth then
		table.insert(
			scope,
			scope:Observer(scrollSpring):onBind(function()
				local y = clampScroll(peek(scrollSpring))
				offset:set(y)
				emitScroll(y)
			end)
		)
	end

	table.insert(
		scope,
		scope
			:Observer(scope:Computed(function(use)
				return math.max(0, use(contentSize).Y - use(viewSize).Y)
			end))
			:onBind(function()
				local max = maxScroll()
				if peek(target) > max then
					target:set(max)
					velocity:set(0)
				end
				if max <= 0.5 then
					barVisible:set(0)
				end
			end)
	)

	if type(props.ScrollOffset) == "table" and State.isState(props.ScrollOffset) then
		table.insert(
			scope,
			scope:Observer(props.ScrollOffset):onChange(function()
				local y = peek(props.ScrollOffset)
				if type(y) == "number" and math.abs(y - peek(target)) > 0.5 then
					scrollTo(y)
				end
			end)
		)
	end

	local function scrollStep(dt: number)
		local v = peek(velocity)
		local y = peek(target)
		if math.abs(v) >= 0.35 then
			local next = y + v * dt
			local decay = math.max(0, 1 - dt * 3.2)
			local clamped = clampScroll(next)
			target:set(clamped)
			velocity:set(if clamped ~= next then 0 else v * decay)
		else
			velocity:set(0)
		end
		if autoHide and peek(draggingBar) < 0.5 and peek(hoveringBar) < 0.5 then
			if Frames.now() - peek(lastActivity) > hideDelay then
				barVisible:set(0)
			end
		end
	end

	local needsStep = scope:Computed(function(use)
		if use(viewSize).Y <= 1 or use(contentSize).Y <= 1 then
			return false
		end
		if inertia and use(velocity) ~= 0 then
			return true
		end
		return autoHide and use(barVisible) ~= 0
	end)

	local stopStep: (() -> ())? = nil
	local function syncStep()
		if peek(needsStep) and stopStep == nil then
			stopStep = Frames.whileActive(function(dt)
				scrollStep(dt)
				if not peek(needsStep) then
					stopStep = nil
					return false
				end
				return true
			end)
		end
	end
	table.insert(scope, scope:Observer(needsStep):onBind(syncStep))
	table.insert(scope, function()
		if stopStep then
			stopStep()
			stopStep = nil
		end
	end)

	local function activeAmount(use: any): number
		return math.clamp(
			use(draggingBarS) + use(railPressedS) * 0.85 + use(hoveringBarS) * 0.35,
			0,
			1
		)
	end

	local function thumbMetrics(use: any): (number, number, number)
		local view = use(viewSize).Y
		local total = math.max(use(contentSize).Y, 1)
		local off = use(offset)
		local trackLen = if use(trackSize).Y > 0 then use(trackSize).Y else math.max(view, 1)
		local max = math.max(0, total - view)
		local ratio = math.clamp(view / total, 0.12, 1)
		local t = if max <= 0 then 0 else math.clamp(off / max, 0, 1)
		local baseLen = trackLen * ratio
		local drag = use(draggingBarS)
		local velStretch = math.min(math.abs(use(stretchS)), baseLen * 0.7)
		local len = math.min(baseLen + drag * baseLen * 0.1 + velStretch, trackLen)
		local pos = t * math.max(trackLen - len, 0)
		local thin = math.max(thumbThickness - drag * 2.5, railThickness + 1)
		return pos, len, thin
	end

	local drag: { Grab: number, Travel: number, Last: number, LastTime: number, Max: number }? = nil

	local rail = Frame({
		Absolute = true,
		Position = { Left = (chromeInner - railThickness) / 2, Top = 0 },
		Size = { railThickness, "100%" },
		CornerRadius = 999,
		BackgroundColor3 = railIdleColor,
		BackgroundTransparency = scope:Computed(function(use)
			if not showRail then
				return 1
			end
			local hide = (1 - use(barVisibleS)) * 0.35
			return math.clamp(0.4 + hide, 0.15, 0.85)
		end),
		PointerEvents = "None",
	})

	local thumb = Frame({
		Absolute = true,
		Position = {
			Left = scope:Computed(function(use)
				local _, _, thin = thumbMetrics(use)
				return (chromeInner - thin) / 2
			end),
			Top = scope:Computed(function(use)
				local pos = thumbMetrics(use)
				return pos
			end),
		},
		Size = {
			scope:Computed(function(use)
				local _, _, thin = thumbMetrics(use)
				return thin
			end),
			scope:Computed(function(use)
				local _, len = thumbMetrics(use)
				return len
			end),
		},
		CornerRadius = 999,
		BackgroundColor3 = scope:Computed(function(use)
			return mix(use(idleColor), use(activeColor), activeAmount(use))
		end),
		BackgroundTransparency = scope:Computed(function(use)
			return math.clamp(0.25 - activeAmount(use) * 0.4, 0, 1)
		end),
		PointerEvents = "None",
	})

	local function onTrackDown(event: any)
		if event.Button ~= 1 then
			return
		end
		bumpActivity()
		local trackLen = peek(trackSize).Y
		local total = math.max(peek(contentSize).Y, 1)
		local view = peek(viewSize).Y
		local max = math.max(0, total - view)
		if max <= 0 then
			return
		end
		local thumbPx = math.clamp(view / total, 0.12, 1) * trackLen
		local localPos = event.LocalY
		local thumbStart = (peek(offset) / max) * (trackLen - thumbPx)
		if localPos >= thumbStart - 2 and localPos <= thumbStart + thumbPx + 2 then
			event:Capture()
			event:StopPropagation()
			draggingBar:set(1)
			hoveringBar:set(1)
			drag = {
				Grab = localPos - thumbStart,
				Travel = math.max(trackLen - thumbPx, 1),
				Last = event.Y,
				LastTime = Frames.now(),
				Max = max,
			}
		elseif railClick then
			railPressed:set(1)
			local t = math.clamp((localPos - thumbPx * 0.5) / math.max(trackLen - thumbPx, 1), 0, 1)
			scrollTo(t * max)
			local until_ = Frames.now() + 0.12
			Frames.whileActive(function()
				if Frames.now() >= until_ then
					railPressed:set(0)
					return false
				end
				return true
			end)
		end
	end

	local function onTrackMove(event: any)
		local state = drag
		if state == nil then
			return
		end
		local now = Frames.now()
		local dt = math.max(now - state.LastTime, 1 / 240)
		stretch:set(math.clamp((event.Y - state.Last) / dt * 0.055, -36, 36))
		state.Last = event.Y
		state.LastTime = now
		local top = event.Y - event.LocalY
		local t = math.clamp((event.Y - top - state.Grab) / state.Travel, 0, 1)
		scrollTo(t * state.Max)
	end

	local function onTrackUp(event: any)
		if drag == nil then
			return
		end
		drag = nil
		draggingBar:set(0)
		stretch:set(0)
		if
			event.LocalX == nil
			or event.LocalX < 0
			or event.LocalX > chromeInner
			or event.LocalY == nil
			or event.LocalY < 0
			or event.LocalY > peek(trackSize).Y
		then
			hoveringBar:set(0)
		end
	end

	local chrome = Frame({
		Absolute = true,
		Position = { Right = 0, Top = 0 },
		Size = { chromeCross, "100%" },
		Padding = { 4, padX },
		Visible = needsScroll,
		AccessibleHidden = true,
		[OnEvent("PointerEnter")] = function()
			hoveringBar:set(1)
			bumpActivity()
		end,
		[OnEvent("PointerLeave")] = function()
			if peek(draggingBar) < 0.5 then
				hoveringBar:set(0)
				railPressed:set(0)
			end
		end,
		[Children] = {
			Frame({
				Size = { "fill", "fill" },
				[Out("AbsoluteSize")] = trackSize,
				Cursor = "default",
				[OnEvent("PointerDown")] = onTrackDown,
				[OnEvent("PointerMove")] = onTrackMove,
				[OnEvent("PointerUp")] = onTrackUp,
				[OnEvent("PointerCancel")] = onTrackUp,
				[Children] = { rail, thumb },
			}),
		},
	})

	local content = Frame({
		Size = { "auto", "auto" },
		Margin = { 0, chromeGutter, 0, 0 },
		Padding = padInset,
		Layout = { Direction = "Column", Gap = if useListLayout then listPad else 0 },
		ScrollOffset = scope:Computed(function(use)
			return { X = 0, Y = use(offset) }
		end),
		[Out("ContentSize")] = contentSize,
		[Children] = props.Children,
	})

	local function onKey(event: any)
		local view = peek(viewSize).Y
		local key = event.Key
		if key == "ArrowDown" then
			scrollBy(56)
		elseif key == "ArrowUp" then
			scrollBy(-56)
		elseif key == "PageDown" then
			scrollBy(view * 0.9)
		elseif key == "PageUp" then
			scrollBy(-view * 0.9)
		elseif key == "Home" then
			scrollTo(0)
		elseif key == "End" then
			scrollTo(maxScroll())
		else
			return
		end
		event:PreventDefault()
	end

	local controller = props.Controller
	if controller then
		controller.ScrollTo = scrollTo
		controller.ScrollBy = scrollBy
	end

	bumpActivity()

	local fade = props.EdgeFade or 0
	local fadeColor = props.EdgeFadeColor
	local edges = {}
	local edged = scope:Computed(function(use)
		local clips = props.ClipsDescendants
		if State.isState(clips) then
			return use(clips) == true
		end
		return clips ~= false
	end)
	if fade > 0 and fadeColor ~= nil then
		local tone = scope:Computed(function(use)
			return use(fadeColor)
		end)
		local function strength(use: any, atTop: boolean): number
			local position = use(offset)
			local room = if atTop then position else math.max(use(contentSize).Y - use(viewSize).Y, 0) - position
			return math.clamp(room / fade, 0, 1)
		end
		table.insert(
			edges,
			Frame({
				Absolute = true,
				Position = { Left = 0, Top = 0 },
				Size = { "100%", fade },
				BackgroundColor3 = tone,
				BackgroundTransparency = scope:Computed(function(use)
					return 1 - strength(use, true)
				end),
				Gradient = scope:Computed(function(use)
					return { Color3 = use(tone), Transparency = 1, Angle = 90 }
				end),
				PointerEvents = "None",
				Visible = edged,
			})
		)
		table.insert(
			edges,
			Frame({
				Absolute = true,
				Position = {
					Left = 0,
					Top = scope:Computed(function(use)
						return math.max(use(viewSize).Y - fade, 0)
					end),
				},
				Size = { "100%", fade },
				BackgroundColor3 = tone,
				BackgroundTransparency = 1,
				Gradient = scope:Computed(function(use)
					return { Color3 = use(tone), Transparency = 1 - strength(use, false), Angle = 90 }
				end),
				PointerEvents = "None",
				Visible = edged,
			})
		)
	end

	local parts = { content }
	for _, edge in edges do
		table.insert(parts, edge)
	end
	table.insert(parts, chrome)

	return Frame({
		Size = props.Size or { "fill", "fill" },
		ClipsDescendants = if props.ClipsDescendants == nil then true else props.ClipsDescendants,
		Layout = { Direction = "Column" },
		Focusable = keyboard,
		Role = "ScrollArea",
		AccessibleLabel = props.AccessibleLabel,
		[Out("AbsoluteSize")] = viewSize,
		[OnEvent("Scroll")] = function(event)
			local delta = event.DeltaY
			if delta == 0 or math.abs(event.DeltaX or 0) > math.abs(delta) or maxScroll() <= 0.5 then
				return
			end
			local current = peek(target)
			local movable = (delta > 0 and current < maxScroll() - 0.5)
				or (delta < 0 and current > 0.5)
			if event.Unit == "Touch" then
				scrollTo(current + delta)
			else
				scrollBy(delta)
			end
			if movable then
				event:StopPropagation()
			end
		end,
		[OnEvent("Fling")] = function(event)
			if maxScroll() <= 0.5 then
				return
			end
			bumpActivity()
			velocity:set(if inertia then event.DeltaY else 0)
			event:StopPropagation()
		end,
		[OnEvent("KeyDown")] = if keyboard then onKey else nil,
		[Children] = parts,
	})
end

return ScrollArea
