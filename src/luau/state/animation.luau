local Color3 = require("../draw/color3")
local Easing = require("./easing")
local Graph = require("./graph")
local Nodes = require("./nodes")

local castToState = Nodes.castToState
local peek = Nodes.peek

local Animation = {}

local EPSILON = 0.002
local active: { [any]: boolean } = {}

local function byCreation(a: any, b: any): boolean
	return a.createdAt < b.createdAt
end

local function activate(node: any)
	active[node] = true
end

local function deactivate(node: any)
	active[node] = nil
end

function Animation.isAnimating(): boolean
	return next(active) ~= nil
end

function Animation.step(dt: number)
	if next(active) == nil then
		return
	end
	local list = {}
	for node in active do
		table.insert(list, node)
	end
	if #list > 1 then
		table.sort(list, byCreation)
	end
	for _, node in list do
		if active[node] then
			node._elapsed += dt
			Graph.change(node)
		end
	end
end

function Animation.reset()
	table.clear(active)
end

local function kindOf(value: any): string?
	local kind = typeof(value)
	if kind == "number" then
		return if value ~= value then nil else "number"
	elseif kind == "vector" then
		return "vector"
	elseif kind == "table" then
		if Color3.is(value) then
			return "Color3"
		end
		local count = #value
		if count == 0 then
			return nil
		end
		for index = 1, count do
			if type(value[index]) ~= "number" then
				return nil
			end
		end
		return `array:{count}`
	end
	return nil
end

local function pack(value: any, kind: string): { number }
	if kind == "number" then
		return { value }
	elseif kind == "vector" then
		return { value.x, value.y, value.z }
	elseif kind == "Color3" then
		local l, a, b = value:ToOklab()
		return { l, a, b, value.A }
	end
	return table.clone(value)
end

local function unpack(values: { number }, kind: string): any
	if kind == "number" then
		return values[1]
	elseif kind == "vector" then
		return vector.create(values[1], values[2], values[3])
	elseif kind == "Color3" then
		return Color3.fromOklab(values[1], values[2], values[3], values[4])
	end
	return table.clone(values)
end

Animation.pack = pack
Animation.unpack = unpack
Animation.kindOf = kindOf

local function sameArray(a: { number }, b: { number }): boolean
	if #a ~= #b then
		return false
	end
	for index = 1, #a do
		if a[index] ~= b[index] then
			return false
		end
	end
	return true
end

local function coefficients(
	time: number,
	damping: number,
	speed: number
): (number, number, number, number)
	if time == 0 or speed == 0 then
		return 1, 0, 0, 1
	end
	if damping > 1 then
		local alpha = math.sqrt(damping ^ 2 - 1)
		local scale = -0.5 / (alpha * speed)
		local z1 = speed * (alpha + damping) * -1
		local z2 = speed * (alpha - damping)
		local exp1 = math.exp(time * z1)
		local exp2 = math.exp(time * z2)
		return (exp2 * z1 - exp1 * z2) * scale,
			(exp1 - exp2) * scale,
			(exp2 - exp1) * scale * speed * speed,
			(exp1 * z1 - exp2 * z2) * scale
	elseif damping == 1 then
		local scaled = time * speed
		local exp = math.exp(-scaled)
		return exp * (scaled + 1), exp * time, exp * (-scaled * speed), exp * (1 - scaled)
	end
	local alpha = speed * math.sqrt(1 - damping ^ 2)
	local overAlpha = 1 / alpha
	local exp = math.exp(-1 * time * speed * damping)
	local sin = math.sin(alpha * time)
	local cos = math.cos(alpha * time)
	local expSin = exp * sin
	local expCos = exp * cos
	local damped = expSin * speed * damping * overAlpha
	return damped + expCos,
		expSin * overAlpha,
		-1 * (expSin * alpha + speed * damping * damped),
		expCos - damped
end

Animation.coefficients = coefficients

local SpringClass = {}
SpringClass.__index = SpringClass
SpringClass.type = "State"
SpringClass.__call = Nodes.read
SpringClass.kind = "Spring"
SpringClass.timeliness = "eager"

local function detach(self: any)
	for dependency in self.dependencySet do
		dependency.dependentSet[self] = nil
		self.dependencySet[dependency] = nil
	end
end

function Animation.Spring(scope: any, goal: any, speed: any?, damping: any?): any
	Nodes.checkScope(scope, "Spring", "scope:Spring(goal, speed, damping)")
	local self = setmetatable({
		createdAt = Graph.nextId(),
		dependencySet = {},
		dependentSet = {},
		lastChange = nil,
		validity = "invalid",
		scope = scope,
		_goal = goal,
		_speed = speed or 10,
		_damping = damping or 1,
		_value = peek(goal),
		_kind = "",
		_activeSpeed = -1,
		_activeDamping = -1,
		_startP = {},
		_startV = {},
		_targetP = {},
		_targetValue = nil,
		_latestP = {},
		_latestV = {},
		_count = 0,
		_elapsed = 0,
	}, SpringClass)
	table.insert(scope, function()
		self.scope = nil
		detach(self)
		deactivate(self)
	end)
	Graph.evaluate(self, true)
	return self
end

local function retarget(
	self: any,
	kind: string,
	goal: any,
	targetP: { number },
	speed: number,
	damping: number,
	discontinuous: boolean
)
	self._targetValue = goal
	self._targetP = targetP
	self._count = #targetP
	if discontinuous then
		self._startP = table.clone(targetP)
		self._latestP = table.clone(targetP)
		self._startV = table.create(self._count, 0)
		self._latestV = table.create(self._count, 0)
	else
		self._startP = table.clone(self._latestP)
		self._startV = table.clone(self._latestV)
	end
	self._kind = kind
	self._activeSpeed = speed
	self._activeDamping = damping
	self._elapsed = 0
end

function SpringClass._evaluate(self: any): boolean
	if self.scope == nil then
		deactivate(self)
		return false
	end
	local goalState = castToState(self._goal)
	if goalState == nil then
		self._value = self._goal
		deactivate(self)
		return false
	end
	Graph.depend(self, goalState)
	local nextGoal = peek(goalState)
	local kind = kindOf(nextGoal)
	local old = self._value
	if kind == nil then
		self._value = nextGoal
		self._kind = ""
		deactivate(self)
		return old ~= nextGoal
	end

	local discontinuous = kind ~= self._kind
	local moving = false
	local newValue
	if discontinuous then
		newValue = nextGoal
	else
		local posPos, posVel, velPos, velVel =
			coefficients(self._elapsed, self._activeDamping, self._activeSpeed)
		for index = 1, self._count do
			local startP = self._startP[index]
			local targetP = self._targetP[index]
			local startV = self._startV[index]
			local startD = startP - targetP
			local latestD = startD * posPos + startV * posVel
			local latestV = startD * velPos + startV * velVel
			if latestD ~= latestD or latestV ~= latestV then
				Graph.report("a Spring produced a NaN and was reset")
				latestD, latestV = 0, 0
			end
			if math.abs(latestD) > EPSILON or math.abs(latestV) > EPSILON then
				moving = true
			end
			self._latestP[index] = latestD + targetP
			self._latestV[index] = latestV
		end
		if moving then
			newValue = unpack(self._latestP, kind)
		else
			for index = 1, self._count do
				self._latestP[index] = self._targetP[index]
				self._latestV[index] = 0
			end
			newValue = self._targetValue
		end
	end

	local speedState = castToState(self._speed)
	if speedState then
		Graph.depend(self, speedState)
	end
	local dampingState = castToState(self._damping)
	if dampingState then
		Graph.depend(self, dampingState)
	end
	local nextSpeed = peek(self._speed)
	local nextDamping = peek(self._damping)
	local targetP = pack(nextGoal, kind)
	if
		discontinuous
		or not sameArray(targetP, self._targetP)
		or nextSpeed ~= self._activeSpeed
		or nextDamping ~= self._activeDamping
	then
		retarget(self, kind, nextGoal, targetP, nextSpeed, nextDamping, discontinuous)
		moving = not discontinuous
	end

	self._value = newValue
	if moving then
		activate(self)
	else
		deactivate(self)
	end
	return old ~= newValue
end

local function checkKind(self: any, value: any, method: string): string
	Graph.evaluate(self, false)
	local kind = kindOf(value)
	if kind ~= self._kind then
		error(
			`Spring:{method} needs a value of the type the spring is animating ({self._kind}), not {kind or typeof(
				value
			)}`,
			3
		)
	end
	return kind :: string
end

function SpringClass.setPosition(self: any, value: any)
	local kind = checkKind(self, value, "setPosition")
	self._startP = pack(value, kind)
	self._startV = table.clone(self._latestV)
	self._latestP = table.clone(self._startP)
	self._elapsed = 0
	activate(self)
	Graph.change(self)
end

function SpringClass.setVelocity(self: any, value: any)
	local kind = checkKind(self, value, "setVelocity")
	self._startP = table.clone(self._latestP)
	self._startV = pack(value, kind)
	self._latestV = table.clone(self._startV)
	self._elapsed = 0
	activate(self)
	Graph.change(self)
end

function SpringClass.addVelocity(self: any, value: any)
	local kind = checkKind(self, value, "addVelocity")
	local added = pack(value, kind)
	for index, velocity in self._latestV do
		added[index] += velocity
	end
	self._startP = table.clone(self._latestP)
	self._startV = added
	self._latestV = table.clone(added)
	self._elapsed = 0
	activate(self)
	Graph.change(self)
end

local TweenClass = {}
TweenClass.__index = TweenClass
TweenClass.type = "State"
TweenClass.__call = Nodes.read
TweenClass.kind = "Tween"
TweenClass.timeliness = "eager"

local DEFAULT_INFO = { Time = 0.25, Easing = "OutQuad", Delay = 0 }

function Animation.Tween(scope: any, goal: any, info: any?): any
	Nodes.checkScope(scope, "Tween", "scope:Tween(goal, info)")
	local self = setmetatable({
		createdAt = Graph.nextId(),
		dependencySet = {},
		dependentSet = {},
		lastChange = nil,
		validity = "invalid",
		scope = scope,
		_goal = goal,
		_info = info or DEFAULT_INFO,
		_value = peek(goal),
		_kind = "",
		_startP = {},
		_targetP = {},
		_targetValue = nil,
		_latestP = {},
		_duration = 0,
		_delay = 0,
		_easing = Easing.Linear,
		_elapsed = 0,
	}, TweenClass)
	table.insert(scope, function()
		self.scope = nil
		detach(self)
		deactivate(self)
	end)
	Graph.evaluate(self, true)
	return self
end

local function resolveEasing(easing: any): (number) -> number
	if type(easing) == "function" then
		return easing
	end
	local found = Easing[easing or "Linear"]
	if found == nil then
		error(`there is no easing named "{tostring(easing)}"`, 0)
	end
	return found
end

function TweenClass._evaluate(self: any): boolean
	if self.scope == nil then
		deactivate(self)
		return false
	end
	local goalState = castToState(self._goal)
	if goalState == nil then
		self._value = self._goal
		deactivate(self)
		return false
	end
	Graph.depend(self, goalState)
	local nextGoal = peek(goalState)
	local kind = kindOf(nextGoal)
	local old = self._value
	if kind == nil then
		self._value = nextGoal
		self._kind = ""
		deactivate(self)
		return old ~= nextGoal
	end

	local discontinuous = kind ~= self._kind
	local moving = false
	local newValue
	if discontinuous then
		newValue = nextGoal
	elseif self._elapsed <= 0 then
		newValue = old
	else
		local ratio = if self._elapsed >= self._delay then 1 else 0
		if self._duration > 0 then
			ratio = math.clamp((self._elapsed - self._delay) / self._duration, 0, 1)
		end
		local eased = self._easing(ratio)
		for index = 1, #self._targetP do
			local start = self._startP[index]
			self._latestP[index] = start + (self._targetP[index] - start) * eased
		end
		moving = ratio < 1
		if moving then
			newValue = unpack(self._latestP, kind)
		else
			self._latestP = table.clone(self._targetP)
			newValue = self._targetValue
		end
	end

	local targetP = pack(nextGoal, kind)
	if discontinuous or not sameArray(targetP, self._targetP) then
		local info = peek(self._info) or DEFAULT_INFO
		self._targetP = targetP
		self._targetValue = nextGoal
		self._startP = if discontinuous then table.clone(targetP) else pack(newValue, kind)
		self._latestP = table.clone(self._startP)
		self._kind = kind
		self._duration = info.Time or DEFAULT_INFO.Time
		self._delay = info.Delay or 0
		self._easing = resolveEasing(info.Easing or DEFAULT_INFO.Easing)
		self._elapsed = 0
		moving = not discontinuous
	end

	self._value = newValue
	if moving then
		activate(self)
	else
		deactivate(self)
	end
	return old ~= newValue
end

return Animation
