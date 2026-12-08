local Frames = {}

type Hook = { Callback: (number) -> boolean, Cancelled: boolean }

type Delay = { Due: number, Callback: () -> (), Cancelled: boolean }

local hooks: { Hook } = {}
local delays: { Delay } = {}
local now = 0
local advanced = false

local function wake()
	if Clover and Clover.requestFrame then
		Clover.requestFrame()
	end
end

function Frames.now(): number
	return now
end

function Frames.whileActive(callback: (number) -> boolean): () -> ()
	local hook: Hook = { Callback = callback, Cancelled = false }
	table.insert(hooks, hook)
	wake()
	return function()
		hook.Cancelled = true
	end
end

function Frames.after(seconds: number, callback: () -> ()): () -> ()
	local delay: Delay = { Due = now + seconds, Callback = callback, Cancelled = false }
	table.insert(delays, delay)
	if Clover and Clover.requestFrameAfter then
		Clover.requestFrameAfter(math.max(seconds, 0))
	else
		wake()
	end
	return function()
		delay.Cancelled = true
	end
end

function Frames.advance(dt: number)
	now += dt
	advanced = true
end

function Frames.nextDelay(): number?
	local soonest: number? = nil
	for _, delay in delays do
		if not delay.Cancelled then
			local wait = math.max(delay.Due - now, 0)
			soonest = if soonest then math.min(soonest, wait) else wait
		end
	end
	return soonest
end

function Frames.run(dt: number)
	if not advanced then
		now += dt
	end
	advanced = false
	local running = table.clone(hooks)
	local waiting = table.clone(delays)
	for _, hook in running do
		if not hook.Cancelled then
			local ok, keep = pcall(hook.Callback, dt)
			if not ok then
				warn(`error in a frame hook: {keep}`)
				hook.Cancelled = true
			elseif keep == false then
				hook.Cancelled = true
			end
		end
	end
	for index = #hooks, 1, -1 do
		if hooks[index].Cancelled then
			table.remove(hooks, index)
		end
	end
	for _, delay in waiting do
		if not delay.Cancelled and now >= delay.Due - 1e-6 then
			delay.Cancelled = true
			local ok, message = pcall(delay.Callback)
			if not ok then
				warn(`error in a delayed callback: {message}`)
			end
		end
	end
	for index = #delays, 1, -1 do
		if delays[index].Cancelled then
			table.remove(delays, index)
		end
	end
end

function Frames.active(): boolean
	return #hooks > 0
end

function Frames.reset()
	table.clear(hooks)
	table.clear(delays)
	now = 0
	advanced = false
end

return Frames
