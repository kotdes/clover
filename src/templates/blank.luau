local elapsed = 0

local function frame(dt: number): { number }
	elapsed += dt
	local pulse = 0.5 + 0.5 * math.sin(elapsed)
	return { 0.12, 0.2 + 0.2 * pulse, 0.3 + 0.3 * pulse, 1 }
end

return {
	frame = frame,
}
