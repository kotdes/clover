local PI = math.pi
local C1 = 1.70158
local C2 = C1 * 1.525
local C3 = C1 + 1
local C4 = (2 * PI) / 3
local C5 = (2 * PI) / 4.5

local function bounceOut(t: number): number
	local n1, d1 = 7.5625, 2.75
	if t < 1 / d1 then
		return n1 * t * t
	elseif t < 2 / d1 then
		t -= 1.5 / d1
		return n1 * t * t + 0.75
	elseif t < 2.5 / d1 then
		t -= 2.25 / d1
		return n1 * t * t + 0.9375
	end
	t -= 2.625 / d1
	return n1 * t * t + 0.984375
end

local Easing: { [string]: (number) -> number } = {}

Easing.Linear = function(t)
	return t
end

local function power(name: string, exponent: number)
	Easing["In" .. name] = function(t)
		return t ^ exponent
	end
	Easing["Out" .. name] = function(t)
		return 1 - (1 - t) ^ exponent
	end
	Easing["InOut" .. name] = function(t)
		if t < 0.5 then
			return 2 ^ (exponent - 1) * t ^ exponent
		end
		return 1 - (-2 * t + 2) ^ exponent / 2
	end
end

power("Quad", 2)
power("Cubic", 3)
power("Quart", 4)
power("Quint", 5)

Easing.InSine = function(t)
	return 1 - math.cos(t * PI / 2)
end
Easing.OutSine = function(t)
	return math.sin(t * PI / 2)
end
Easing.InOutSine = function(t)
	return -(math.cos(PI * t) - 1) / 2
end

Easing.InExpo = function(t)
	return if t == 0 then 0 else 2 ^ (10 * t - 10)
end
Easing.OutExpo = function(t)
	return if t == 1 then 1 else 1 - 2 ^ (-10 * t)
end
Easing.InOutExpo = function(t)
	if t == 0 or t == 1 then
		return t
	elseif t < 0.5 then
		return 2 ^ (20 * t - 10) / 2
	end
	return (2 - 2 ^ (-20 * t + 10)) / 2
end

Easing.InCirc = function(t)
	return 1 - math.sqrt(1 - t * t)
end
Easing.OutCirc = function(t)
	return math.sqrt(1 - (t - 1) ^ 2)
end
Easing.InOutCirc = function(t)
	if t < 0.5 then
		return (1 - math.sqrt(1 - (2 * t) ^ 2)) / 2
	end
	return (math.sqrt(1 - (-2 * t + 2) ^ 2) + 1) / 2
end

Easing.InBack = function(t)
	return C3 * t * t * t - C1 * t * t
end
Easing.OutBack = function(t)
	return 1 + C3 * (t - 1) ^ 3 + C1 * (t - 1) ^ 2
end
Easing.InOutBack = function(t)
	if t < 0.5 then
		return ((2 * t) ^ 2 * ((C2 + 1) * 2 * t - C2)) / 2
	end
	return ((2 * t - 2) ^ 2 * ((C2 + 1) * (t * 2 - 2) + C2) + 2) / 2
end

Easing.InElastic = function(t)
	if t == 0 or t == 1 then
		return t
	end
	return -(2 ^ (10 * t - 10)) * math.sin((t * 10 - 10.75) * C4)
end
Easing.OutElastic = function(t)
	if t == 0 or t == 1 then
		return t
	end
	return 2 ^ (-10 * t) * math.sin((t * 10 - 0.75) * C4) + 1
end
Easing.InOutElastic = function(t)
	if t == 0 or t == 1 then
		return t
	elseif t < 0.5 then
		return -(2 ^ (20 * t - 10) * math.sin((20 * t - 11.125) * C5)) / 2
	end
	return (2 ^ (-20 * t + 10) * math.sin((20 * t - 11.125) * C5)) / 2 + 1
end

Easing.InBounce = function(t)
	return 1 - bounceOut(1 - t)
end
Easing.OutBounce = bounceOut
Easing.InOutBounce = function(t)
	if t < 0.5 then
		return (1 - bounceOut(1 - 2 * t)) / 2
	end
	return (1 + bounceOut(2 * t - 1)) / 2
end

return Easing
