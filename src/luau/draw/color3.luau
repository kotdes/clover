local Color3 = {}
Color3.__index = Color3

export type Color3 = typeof(setmetatable(
	{} :: { R: number, G: number, B: number, A: number },
	Color3
))

export type Space = "RGB" | "Linear" | "Oklab" | "Oklch"

local WHITE_X, WHITE_Y, WHITE_Z = 0.95047, 1.0, 1.08883
local LAB_EPSILON = 216 / 24389
local LAB_KAPPA = 24389 / 27
local GAMUT_TOLERANCE = 0.0001

local function clamp01(value: number): number
	return math.clamp(value, 0, 1)
end

local function make(r: number, g: number, b: number, a: number?): Color3
	return setmetatable(
		{ R = clamp01(r), G = clamp01(g), B = clamp01(b), A = clamp01(a or 1) },
		Color3
	) :: any
end

local function toLinear(channel: number): number
	if channel <= 0.04045 then
		return channel / 12.92
	end
	return ((channel + 0.055) / 1.055) ^ 2.4
end

local function fromLinear(channel: number): number
	channel = clamp01(channel)
	if channel <= 0.0031308 then
		return channel * 12.92
	end
	return 1.055 * channel ^ (1 / 2.4) - 0.055
end

local function cbrt(value: number): number
	return math.sign(value) * math.abs(value) ^ (1 / 3)
end

local function linearToXyz(r: number, g: number, b: number): (number, number, number)
	return 0.4124564 * r + 0.3575761 * g + 0.1804375 * b,
		0.2126729 * r + 0.7151522 * g + 0.0721750 * b,
		0.0193339 * r + 0.1191920 * g + 0.9503041 * b
end

local function xyzToLinear(x: number, y: number, z: number): (number, number, number)
	return 3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
		-0.9692660 * x + 1.8760108 * y + 0.0415560 * z,
		0.0556434 * x - 0.2040259 * y + 1.0572252 * z
end

local function labForward(t: number): number
	if t > LAB_EPSILON then
		return cbrt(t)
	end
	return (LAB_KAPPA * t + 16) / 116
end

local function labInverse(t: number): number
	local cubed = t * t * t
	if cubed > LAB_EPSILON then
		return cubed
	end
	return (116 * t - 16) / LAB_KAPPA
end

local function linearToOklab(r: number, g: number, b: number): (number, number, number)
	local l = cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
	local m = cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
	local s = cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
	return 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
		1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
		0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
end

local function oklabToLinear(lightness: number, a: number, b: number): (number, number, number)
	local l = lightness + 0.3963377774 * a + 0.2158037573 * b
	local m = lightness - 0.1055613458 * a - 0.0638541728 * b
	local s = lightness - 0.0894841775 * a - 1.2914855480 * b
	l, m, s = l * l * l, m * m * m, s * s * s
	return 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
		-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
		-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
end

local function inGamut(r: number, g: number, b: number): boolean
	return r >= -GAMUT_TOLERANCE
		and r <= 1 + GAMUT_TOLERANCE
		and g >= -GAMUT_TOLERANCE
		and g <= 1 + GAMUT_TOLERANCE
		and b >= -GAMUT_TOLERANCE
		and b <= 1 + GAMUT_TOLERANCE
end

local function fromLinearRGB(r: number, g: number, b: number, a: number?): Color3
	return make(fromLinear(r), fromLinear(g), fromLinear(b), a)
end

local function fromOklabValues(lightness: number, a: number, b: number, alpha: number?): Color3
	local r, g, bl = oklabToLinear(lightness, a, b)
	return fromLinearRGB(r, g, bl, alpha)
end

local function fromOklchValues(
	lightness: number,
	chroma: number,
	hue: number,
	alpha: number?
): Color3
	if lightness >= 1 then
		return make(1, 1, 1, alpha)
	elseif lightness <= 0 then
		return make(0, 0, 0, alpha)
	end
	chroma = math.max(chroma, 0)
	local radians = math.rad(hue)
	local cosine, sine = math.cos(radians), math.sin(radians)
	local r, g, b = oklabToLinear(lightness, chroma * cosine, chroma * sine)
	if inGamut(r, g, b) then
		return fromLinearRGB(r, g, b, alpha)
	end
	local low, high = 0, chroma
	for _ = 1, 24 do
		local middle = (low + high) / 2
		if inGamut(oklabToLinear(lightness, middle * cosine, middle * sine)) then
			low = middle
		else
			high = middle
		end
	end
	local mappedR, mappedG, mappedB = oklabToLinear(lightness, low * cosine, low * sine)
	return fromLinearRGB(mappedR, mappedG, mappedB, alpha)
end

local function hsvToRGB(h: number, s: number, v: number): (number, number, number)
	h = (h % 1) * 6
	local sector = math.floor(h)
	local fraction = h - sector
	local p = v * (1 - s)
	local q = v * (1 - fraction * s)
	local t = v * (1 - (1 - fraction) * s)
	sector = sector % 6
	if sector == 0 then
		return v, t, p
	elseif sector == 1 then
		return q, v, p
	elseif sector == 2 then
		return p, v, t
	elseif sector == 3 then
		return p, q, v
	elseif sector == 4 then
		return t, p, v
	end
	return v, p, q
end

function Color3.new(r: number?, g: number?, b: number?, a: number?): Color3
	return make(r or 0, g or 0, b or 0, a)
end

function Color3.fromRGB(r: number?, g: number?, b: number?, a: number?): Color3
	return make((r or 0) / 255, (g or 0) / 255, (b or 0) / 255, a)
end

function Color3.fromHex(hex: string): Color3
	local digits = string.match(hex, "^#?(%x+)$")
	if digits == nil then
		error(`invalid hex colour "{hex}"`, 2)
	end
	local length = #digits
	if length == 3 or length == 4 then
		digits = string.gsub(digits, ".", "%0%0")
	elseif length ~= 6 and length ~= 8 then
		error(`hex colour "{hex}" must have 3, 4, 6 or 8 digits`, 2)
	end
	local alpha = if #digits == 8 then tonumber(string.sub(digits, 7, 8), 16) :: number / 255 else 1
	return make(
		tonumber(string.sub(digits, 1, 2), 16) :: number / 255,
		tonumber(string.sub(digits, 3, 4), 16) :: number / 255,
		tonumber(string.sub(digits, 5, 6), 16) :: number / 255,
		alpha
	)
end

function Color3.fromHSV(h: number, s: number, v: number, a: number?): Color3
	local r, g, b = hsvToRGB(h, clamp01(s), clamp01(v))
	return make(r, g, b, a)
end

function Color3.fromHSB(hue: number, saturation: number, brightness: number, a: number?): Color3
	return Color3.fromHSV(hue / 360, saturation / 100, brightness / 100, a)
end

function Color3.fromHSL(hue: number, saturation: number, lightness: number, a: number?): Color3
	local s, l = clamp01(saturation / 100), clamp01(lightness / 100)
	local v = l + s * math.min(l, 1 - l)
	local sv = if v == 0 then 0 else 2 * (1 - l / v)
	return Color3.fromHSV(hue / 360, sv, v, a)
end

function Color3.fromLinear(r: number, g: number, b: number, a: number?): Color3
	return fromLinearRGB(r, g, b, a)
end

function Color3.fromXYZ(x: number, y: number, z: number, a: number?): Color3
	local r, g, b = xyzToLinear(x, y, z)
	return fromLinearRGB(r, g, b, a)
end

function Color3.fromLab(lightness: number, a: number, b: number, alpha: number?): Color3
	local fy = (lightness + 16) / 116
	local fx = fy + a / 500
	local fz = fy - b / 200
	local x, y, z = labInverse(fx) * WHITE_X, labInverse(fy) * WHITE_Y, labInverse(fz) * WHITE_Z
	if lightness <= LAB_KAPPA * LAB_EPSILON then
		y = lightness / LAB_KAPPA
	end
	local r, g, bl = xyzToLinear(x, y, z)
	return fromLinearRGB(r, g, bl, alpha)
end

function Color3.fromLCH(lightness: number, chroma: number, hue: number, alpha: number?): Color3
	local radians = math.rad(hue)
	return Color3.fromLab(lightness, chroma * math.cos(radians), chroma * math.sin(radians), alpha)
end

function Color3.fromOklab(lightness: number, a: number, b: number, alpha: number?): Color3
	return fromOklabValues(lightness, a, b, alpha)
end

function Color3.fromOklch(lightness: number, chroma: number, hue: number, alpha: number?): Color3
	return fromOklchValues(lightness, chroma, hue, alpha)
end

function Color3.is(value: any): boolean
	return type(value) == "table" and getmetatable(value) == Color3
end

function Color3.pack(colour: Color3, transparency: number?): number
	local alpha = colour.A * (1 - (transparency or 0))
	local r = math.floor(clamp01(colour.R) * 255 + 0.5)
	local g = math.floor(clamp01(colour.G) * 255 + 0.5)
	local b = math.floor(clamp01(colour.B) * 255 + 0.5)
	local a = math.floor(clamp01(alpha) * 255 + 0.5)
	return r + g * 256 + b * 65536 + a * 16777216
end

function Color3.__eq(a: Color3, b: Color3): boolean
	return a.R == b.R and a.G == b.G and a.B == b.B and a.A == b.A
end

function Color3.__tostring(self: Color3): string
	if self.A < 1 then
		return string.format("%g, %g, %g, %g", self.R, self.G, self.B, self.A)
	end
	return string.format("%g, %g, %g", self.R, self.G, self.B)
end

function Color3.Pack(self: Color3, transparency: number?): number
	return Color3.pack(self, transparency)
end

function Color3.WithAlpha(self: Color3, alpha: number): Color3
	return make(self.R, self.G, self.B, alpha)
end

function Color3.ToRGB(self: Color3): (number, number, number)
	return math.floor(self.R * 255 + 0.5),
		math.floor(self.G * 255 + 0.5),
		math.floor(self.B * 255 + 0.5)
end

function Color3.ToHex(self: Color3, includeAlpha: boolean?): string
	local r, g, b = self:ToRGB()
	if includeAlpha == true or (includeAlpha == nil and self.A < 1) then
		return string.format("#%02X%02X%02X%02X", r, g, b, math.floor(self.A * 255 + 0.5))
	end
	return string.format("#%02X%02X%02X", r, g, b)
end

function Color3.ToHSV(self: Color3): (number, number, number)
	local r, g, b = self.R, self.G, self.B
	local high = math.max(r, g, b)
	local low = math.min(r, g, b)
	local delta = high - low
	local hue = 0
	if delta > 0 then
		if high == r then
			hue = ((g - b) / delta) % 6
		elseif high == g then
			hue = (b - r) / delta + 2
		else
			hue = (r - g) / delta + 4
		end
		hue /= 6
	end
	return hue, if high == 0 then 0 else delta / high, high
end

function Color3.ToHSB(self: Color3): (number, number, number)
	local h, s, v = self:ToHSV()
	return h * 360, s * 100, v * 100
end

function Color3.ToHSL(self: Color3): (number, number, number)
	local h, s, v = self:ToHSV()
	local l = v * (1 - s / 2)
	local sl = if l == 0 or l == 1 then 0 else (v - l) / math.min(l, 1 - l)
	return h * 360, sl * 100, l * 100
end

function Color3.ToLinear(self: Color3): (number, number, number)
	return toLinear(self.R), toLinear(self.G), toLinear(self.B)
end

function Color3.ToXYZ(self: Color3): (number, number, number)
	return linearToXyz(self:ToLinear())
end

function Color3.ToLab(self: Color3): (number, number, number)
	local x, y, z = self:ToXYZ()
	local fx, fy, fz = labForward(x / WHITE_X), labForward(y / WHITE_Y), labForward(z / WHITE_Z)
	return 116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)
end

function Color3.ToLCH(self: Color3): (number, number, number)
	local lightness, a, b = self:ToLab()
	return lightness, math.sqrt(a * a + b * b), math.deg(math.atan2(b, a)) % 360
end

function Color3.ToOklab(self: Color3): (number, number, number)
	return linearToOklab(self:ToLinear())
end

function Color3.ToOklch(self: Color3): (number, number, number)
	local lightness, a, b = self:ToOklab()
	return lightness, math.sqrt(a * a + b * b), math.deg(math.atan2(b, a)) % 360
end

function Color3.Lerp(self: Color3, goal: Color3, alpha: number, space: Space?): Color3
	local t = alpha
	local mode = space or "RGB"
	local from, to = self.A, goal.A
	local resultAlpha = from + (to - from) * t
	local w1, w2 = (1 - t) * from, t * to
	local total = w1 + w2
	if total <= 0 then
		w1, w2, total = 1 - t, t, 1
	end
	w1, w2 = w1 / total, w2 / total

	if mode == "RGB" then
		return make(
			self.R * w1 + goal.R * w2,
			self.G * w1 + goal.G * w2,
			self.B * w1 + goal.B * w2,
			resultAlpha
		)
	elseif mode == "Linear" then
		local r1, g1, b1 = self:ToLinear()
		local r2, g2, b2 = goal:ToLinear()
		return fromLinearRGB(r1 * w1 + r2 * w2, g1 * w1 + g2 * w2, b1 * w1 + b2 * w2, resultAlpha)
	elseif mode == "Oklab" then
		local l1, a1, b1 = self:ToOklab()
		local l2, a2, b2 = goal:ToOklab()
		return fromOklabValues(l1 * w1 + l2 * w2, a1 * w1 + a2 * w2, b1 * w1 + b2 * w2, resultAlpha)
	end
	local l1, c1, h1 = self:ToOklch()
	local l2, c2, h2 = goal:ToOklch()
	if c1 < 0.0001 then
		h1 = h2
	elseif c2 < 0.0001 then
		h2 = h1
	end
	local difference = ((h2 - h1 + 180) % 360) - 180
	return fromOklchValues(l1 + (l2 - l1) * t, c1 + (c2 - c1) * t, h1 + difference * t, resultAlpha)
end

function Color3.Mix(self: Color3, other: Color3, amount: number?): Color3
	return self:Lerp(other, amount or 0.5, "Oklab")
end

function Color3.Lighten(self: Color3, amount: number): Color3
	local lightness, chroma, hue = self:ToOklch()
	return fromOklchValues(lightness + amount, chroma, hue, self.A)
end

function Color3.Darken(self: Color3, amount: number): Color3
	return self:Lighten(-amount)
end

function Color3.Saturate(self: Color3, amount: number): Color3
	local lightness, chroma, hue = self:ToOklch()
	return fromOklchValues(lightness, chroma + amount, hue, self.A)
end

function Color3.Desaturate(self: Color3, amount: number): Color3
	return self:Saturate(-amount)
end

function Color3.RotateHue(self: Color3, degrees: number): Color3
	local lightness, chroma, hue = self:ToOklch()
	return fromOklchValues(lightness, chroma, hue + degrees, self.A)
end

function Color3.Invert(self: Color3): Color3
	return make(1 - self.R, 1 - self.G, 1 - self.B, self.A)
end

function Color3.Over(self: Color3, background: Color3): Color3
	local alpha = self.A
	local backAlpha = background.A
	local outAlpha = alpha + backAlpha * (1 - alpha)
	if outAlpha <= 0 then
		return make(0, 0, 0, 0)
	end
	local weight = backAlpha * (1 - alpha)
	return make(
		(self.R * alpha + background.R * weight) / outAlpha,
		(self.G * alpha + background.G * weight) / outAlpha,
		(self.B * alpha + background.B * weight) / outAlpha,
		outAlpha
	)
end

local OPAQUE_WHITE = make(1, 1, 1, 1)

local function flatten(foreground: Color3, background: Color3): (Color3, Color3)
	local backdrop = if background.A < 1 then background:Over(OPAQUE_WHITE) else background
	local front = if foreground.A < 1 then foreground:Over(backdrop) else foreground
	return front, backdrop
end

function Color3.Luminance(self: Color3): number
	local _, y = self:ToXYZ()
	return y
end

function Color3.ContrastRatio(self: Color3, background: Color3): number
	local front, backdrop = flatten(self, background)
	local a, b = front:Luminance(), backdrop:Luminance()
	return (math.max(a, b) + 0.05) / (math.min(a, b) + 0.05)
end

local WCAG_THRESHOLDS = {
	AA = { Normal = 4.5, Large = 3, UI = 3 },
	AAA = { Normal = 7, Large = 4.5, UI = 3 },
}

function Color3.MeetsWCAG(
	self: Color3,
	background: Color3,
	level: ("AA" | "AAA")?,
	size: ("Normal" | "Large" | "UI")?
): boolean
	local required = WCAG_THRESHOLDS[level or "AA"][size or "Normal"]
	return self:ContrastRatio(background) >= required
end

local function apcaLuminance(colour: Color3): number
	local y = 0.2126729 * colour.R ^ 2.4 + 0.7151522 * colour.G ^ 2.4 + 0.0721750 * colour.B ^ 2.4
	if y < 0.022 then
		y += (0.022 - y) ^ 1.414
	end
	return y
end

function Color3.APCA(self: Color3, background: Color3): number
	local front, backdrop = flatten(self, background)
	local text, ground = apcaLuminance(front), apcaLuminance(backdrop)
	if math.abs(ground - text) < 0.0005 then
		return 0
	end
	if ground > text then
		local contrast = (ground ^ 0.56 - text ^ 0.57) * 1.14
		return if contrast < 0.1 then 0 else (contrast - 0.027) * 100
	end
	local contrast = (ground ^ 0.65 - text ^ 0.62) * 1.14
	return if contrast > -0.1 then 0 else (contrast + 0.027) * 100
end

local SEARCH_STEPS = 64

function Color3.WithContrast(self: Color3, background: Color3, ratio: number): Color3
	if self:ContrastRatio(background) >= ratio then
		return self
	end
	local lightness, chroma, hue = self:ToOklch()

	local function attempt(goal: number): Color3?
		local function at(step: number): Color3
			return fromOklchValues(
				lightness + (goal - lightness) * step / SEARCH_STEPS,
				chroma,
				hue,
				self.A
			)
		end
		if at(SEARCH_STEPS):ContrastRatio(background) < ratio then
			return nil
		end
		local low = 0
		local high = SEARCH_STEPS
		for step = 1, SEARCH_STEPS do
			if at(step):ContrastRatio(background) >= ratio then
				high = step
				break
			end
			low = step
		end
		local from, to = low, high
		for _ = 1, 20 do
			local middle = (from + to) / 2
			local candidate = fromOklchValues(
				lightness + (goal - lightness) * middle / SEARCH_STEPS,
				chroma,
				hue,
				self.A
			)
			if candidate:ContrastRatio(background) >= ratio then
				to = middle
			else
				from = middle
			end
		end
		return fromOklchValues(
			lightness + (goal - lightness) * to / SEARCH_STEPS,
			chroma,
			hue,
			self.A
		)
	end

	local lighter = attempt(1)
	local darker = attempt(0)
	if lighter and darker then
		local lighterShift = select(1, lighter:ToOklch()) - lightness
		local darkerShift = lightness - select(1, darker:ToOklch())
		return if lighterShift <= darkerShift then lighter else darker
	end
	return lighter
		or darker
		or (
			if background:Over(OPAQUE_WHITE):Luminance() > 0.18
				then make(0, 0, 0, self.A)
				else make(1, 1, 1, self.A)
		)
end

function Color3.bestContrast(background: Color3, candidates: { Color3 }): Color3
	local best = candidates[1]
	local bestRatio = best:ContrastRatio(background)
	for index = 2, #candidates do
		local ratio = candidates[index]:ContrastRatio(background)
		if ratio > bestRatio then
			best, bestRatio = candidates[index], ratio
		end
	end
	return best
end

return Color3
