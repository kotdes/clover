local A11y = require("./a11y")
local Frames = require("./frames")
local Color3 = require("../draw/color3")
local DrawList = require("../draw/drawlist")
local Elements = require("./elements")
local Input = require("./input")
local Profile = require("./profile")
local Scene = require("./scene")
local System = require("./system")
local State = require("../state/state")
local Reactive = require("../state/reactive")

local MAX_STEP = 1 / 20

export type Handle = {
	cancel: () -> (),
}

export type App = {
	every: (seconds: number, callback: () -> ()) -> Handle,
	after: (seconds: number, callback: () -> ()) -> Handle,
	wake: () -> (),
	on: (kind: string, callback: (any) -> ()) -> () -> (),
	focus: (element: any) -> boolean,
	blur: () -> (),
	focused: () -> any?,
	announce: (message: string, assertive: boolean?) -> (),
	setFocusTrap: (target: any?) -> (),
	a11yTree: () -> any,
	announcements: () -> { any },
	insets: any,
	system: any,
	window: any,
}

local App = {}

local function request()
	local host = Clover
	if host and host.requestFrame then
		host.requestFrame()
	end
end

local function requestAfter(seconds: number)
	local host = Clover
	if host and host.requestFrameAfter then
		host.requestFrameAfter(seconds)
	end
end

function App.mount(
	setup: (scope: any, app: App) -> Elements.Element,
	options: { Background: any?, TimeScale: number?, Chrome: any? }?
): { [string]: any }
	local timeScale = if options and options.TimeScale then options.TimeScale else 1
	local background = if options and options.Background
		then options.Background
		else Color3.new(1, 1, 1)
	if options and options.Chrome and Clover and Clover.window and Clover.window.setChrome then
		Clover.window.setChrome(options.Chrome)
		local lights = options.Chrome.TrafficLights
		if lights and Clover.window.setTrafficLights then
			Clover.window.setTrafficLights(lights.X or 0, lights.Y or 0)
		end
	end
	local scope = State.scoped(State)
	local insets = scope:Value({ Top = 0, Left = 0, ButtonCenter = 0, ButtonBottom = 0, Radius = 0 })
	local windowState = scope:Value({ Width = 0, Height = 0, Scale = 1 })
	local reported = Clover and Clover.system
	local function toColor3(c: any): any
		if c == nil then
			return nil
		end
		if Color3.is(c) then
			return c
		end
		if type(c) == "table" and c.R ~= nil and c.G ~= nil and c.B ~= nil then
			return Color3.new(c.R, c.G, c.B)
		end
		return nil
	end

	local defaultLocale = reported and reported.Locale or "en-US"
	local system = scope:Value({
		Theme = reported and reported.Theme or "Light",
		ReducedMotion = reported and reported.ReducedMotion == true,
		HighContrast = reported and reported.HighContrast == true,
		ReducedTransparency = reported and reported.ReducedTransparency == true,
		DifferentiateWithoutColor = reported and reported.DifferentiateWithoutColor == true,
		InvertColors = reported and reported.InvertColors == true,
		AccentColor = toColor3(reported and reported.AccentColor),
		Platform = reported and reported.Platform or "unknown",
		Locale = defaultLocale,
		Languages = reported and reported.Languages or { defaultLocale },
	})
	local reducedMotion = reported ~= nil and reported.ReducedMotion == true
	local timers: { { Interval: number?, Next: number, Callback: () -> (), Cancelled: boolean } } =
		{}
	local clock = 0
	local scene = Scene.new()
	scene.reuse = Clover ~= nil and Clover.paintReuse == true
	local input = Input.new(scene)
	local a11y = A11y.new()
	local a11yStale = false
	local function syncA11y()
		if Clover ~= nil and Clover.a11y ~= nil then
			a11y:sync(scene, input.focused)
			a11yStale = false
		else
			a11yStale = true
		end
	end
	local function flushA11y()
		if a11yStale then
			a11yStale = false
			a11y:sync(scene, input.focused)
		end
	end
	System.on("AccessibilityAction", function(event)
		a11y:handleAction(input, event)
	end)
	System.setInjector(function(events)
		input:dispatch(events)
	end)

	local app: App = {
		insets = insets,
		system = system,
		window = windowState,
		on = function(kind, callback)
			return input:on(kind, callback)
		end,
		focus = function(element)
			return input:focus(element)
		end,
		blur = function()
			input:blur()
		end,
		focused = function()
			return input:focusedElement()
		end,
		announce = function(message, assertive)
			a11y:announce(message, assertive)
		end,
		setFocusTrap = function(target)
			input:setFocusTrap(target)
		end,
		a11yTree = function()
			flushA11y()
			return a11y.tree
		end,
		announcements = function()
			flushA11y()
			return a11y.announcements
		end,
		every = function(seconds, callback)
			local timer = {
				Interval = seconds,
				Next = clock + seconds,
				Callback = callback,
				Cancelled = false,
			}
			table.insert(timers, timer)
			request()
			return {
				cancel = function()
					timer.Cancelled = true
				end,
			}
		end,
		after = function(seconds, callback)
			local timer =
				{ Interval = nil, Next = clock + seconds, Callback = callback, Cancelled = false }
			table.insert(timers, timer)
			request()
			return {
				cancel = function()
					timer.Cancelled = true
				end,
			}
		end,
		wake = request,
	}

	local root = Reactive.within(scope, function()
		return setup(scope, app)
	end)
	if not Elements.is(root) then
		error("App.mount needs a function that returns an element such as Frame { ... }", 2)
	end

	local settle = scope:Value(0)
	local list = DrawList.new()
	local renderedVersion = -1
	local lastWidth, lastHeight, lastScale = 0, 0, 0
	local lastFocused: any = nil
	local lastA11ySync = -math.huge
	local a11yPending = false

	local function runTimers()
		local due = {}
		for _, timer in timers do
			if not timer.Cancelled and clock >= timer.Next then
				table.insert(due, timer)
			end
		end
		for _, timer in due do
			if timer.Cancelled then
				continue
			end
			if timer.Interval then
				timer.Next = clock + timer.Interval
			else
				timer.Cancelled = true
			end
			local ok, message = pcall(timer.Callback)
			if not ok then
				warn(`error in a timer: {message}`)
			end
		end
		for index = #timers, 1, -1 do
			if timers[index].Cancelled then
				table.remove(timers, index)
			end
		end
	end

	local lastRegions = ""
	local function fallbackDragStrip()
		local strip = State.peek(insets).Top
		if #scene.dragRegions > 0 or strip <= 0 then
			return
		end
		local width = Clover.window.Width / Clover.window.Scale
		table.insert(scene.dragRegions, { 0, 0, width, strip })
		for index = 1, scene.hitCount do
			local hit = scene.hits[index]
			local spec = hit.Item.spec
			
			if
				hit.Y < strip
				and hit.Height <= strip * 2
				and hit.Width <= width * 0.5
				and (
					next(hit.Item.element.Handlers) ~= nil
					or spec.Focusable == true
					or spec.TextInput == true
				)
			then
				table.insert(scene.dragExcludes, { hit.X, hit.Y, hit.Width, hit.Height })
			end
		end
	end

	local function publishDragRegions()
		fallbackDragStrip()
		local parts = {}
		for _, kind in { scene.dragRegions, scene.dragExcludes } do
			local rects = {}
			for _, rect in kind do
				table.insert(rects, `{rect[1]},{rect[2]},{rect[3]},{rect[4]}`)
			end
			table.insert(parts, table.concat(rects, ";"))
		end
		local signature = table.concat(parts, "|")
		if signature ~= lastRegions then
			lastRegions = signature
			if Clover.window.setDragRegions then
				Clover.window.setDragRegions(scene.dragRegions, scene.dragExcludes)
			end
		end
	end

	local function frame(dt: number, events: any)
		local screen = Clover.window
		local measured = screen.Insets
		if measured then
			local current = State.peek(insets)
			if
				current.Top ~= measured.Top
				or current.Left ~= measured.Left
				or current.ButtonCenter ~= measured.ButtonCenter
				or current.ButtonBottom ~= measured.ButtonBottom
				or current.Radius ~= measured.Radius
				or current.Bottom ~= measured.Bottom
			then
				insets:set({
					Top = measured.Top,
					Left = measured.Left,
					ButtonCenter = measured.ButtonCenter,
					ButtonBottom = measured.ButtonBottom,
					Radius = measured.Radius,
					Bottom = measured.Bottom,
				})
			end
		end
		local host = Clover.system
		if host then
			reducedMotion = host.ReducedMotion == true
			local highContrast = host.HighContrast == true
			local reducedTransparency = host.ReducedTransparency == true
			local differentiateWithoutColor = host.DifferentiateWithoutColor == true
			local invertColors = host.InvertColors == true
			local accentColor = toColor3(host.AccentColor)
			local known = State.peek(system)
			local hostLocale = host.Locale or known.Locale
			local hostLanguages = host.Languages or known.Languages
			if
				known.Theme ~= host.Theme
				or known.ReducedMotion ~= reducedMotion
				or known.HighContrast ~= highContrast
				or known.ReducedTransparency ~= reducedTransparency
				or known.DifferentiateWithoutColor ~= differentiateWithoutColor
				or known.InvertColors ~= invertColors
				or known.AccentColor ~= accentColor
				or known.Locale ~= hostLocale
			then
				system:set({
					Theme = host.Theme,
					ReducedMotion = reducedMotion,
					HighContrast = highContrast,
					ReducedTransparency = reducedTransparency,
					DifferentiateWithoutColor = differentiateWithoutColor,
					InvertColors = invertColors,
					AccentColor = accentColor,
					Platform = known.Platform,
					Locale = hostLocale,
					Languages = hostLanguages,
				})
			end
		end
		clock += dt
		Frames.advance(dt)
		if events and #events > 0 then
			local plain = events
			for _, event in events do
				if event.Kind == "Host" then
					plain = {}
					for _, other in events do
						if not System.dispatch(other) then
							table.insert(plain, other)
						end
					end
					break
				end
			end
			if #plain > 0 then
				input:dispatch(plain)
			end
		end
		runTimers()
		Frames.run(dt)
		State.step(if reducedMotion then 10 else math.min(dt, MAX_STEP) * timeScale)

		local animatedImage = Clover and Clover.advanceImages and Clover.advanceImages(math.min(dt, MAX_STEP)) == true
		local version = State.version()
		local resized = screen.Width ~= lastWidth
			or screen.Height ~= lastHeight
			or screen.Scale ~= lastScale
		local result = nil
		if resized or version ~= renderedVersion or animatedImage then
			lastWidth, lastHeight, lastScale = screen.Width, screen.Height, screen.Scale
			if resized then
				windowState:set({
					Width = screen.Width / screen.Scale,
					Height = screen.Height / screen.Scale,
					Scale = screen.Scale,
				})
			end
			renderedVersion = State.version()
			local bg = State.peek(background)
			list:reset(screen.Width, screen.Height, screen.Scale, bg:Pack())
			scene.render(
				root,
				list,
				screen.Width / screen.Scale,
				screen.Height / screen.Scale,
				screen.Scale
			)
			result = list:finish()
			if Clover.window.setDragRegions then
				publishDragRegions()
			end
			Profile.frame()
			input:refresh()
			local animating = State.isAnimating() or Frames.active()
			local focusChanged = input.focused ~= lastFocused
			lastFocused = input.focused
			if focusChanged or not animating or (clock - lastA11ySync) >= 0.25 then
				syncA11y()
				lastA11ySync = clock
				a11yPending = false
			else
				a11yPending = true
			end
			if scene.motion then
				Frames.after(0.08, function()
					settle:set(State.peek(settle) + 1)
				end)
			end
		elseif input.focused ~= lastFocused or (a11yPending and not (State.isAnimating() or Frames.active())) then
			lastFocused = input.focused
			syncA11y()
			lastA11ySync = clock
			a11yPending = false
		end

		if State.isAnimating() or State.version() ~= renderedVersion or Frames.active() or animatedImage then
			request()
		end
		local soonest: number? = nil
		for _, timer in timers do
			if not timer.Cancelled then
				soonest = if soonest then math.min(soonest, timer.Next) else timer.Next
			end
		end
		if soonest then
			requestAfter(math.max(soonest - clock, 0))
		end
		local delayed = Frames.nextDelay()
		if delayed then
			requestAfter(delayed)
		end
		return result
	end

	return {
		OnDemand = true,
		frame = frame,
		report = Profile.report,
		reset = Profile.reset,
		scope = scope,
		input = input,
		destroy = function()
			for _, timer in timers do
				timer.Cancelled = true
			end
			table.clear(timers)
			System.on("AccessibilityAction", nil)
			System.setInjector(nil)
			scene.reset()
			State.doCleanup(scope)
			Frames.reset()
		end,
	}
end

return App
