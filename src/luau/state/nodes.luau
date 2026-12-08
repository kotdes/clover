local Graph = require("./graph")
local Scope = require("./scope")

local Nodes = {}

local function isSimilar(a: any, b: any): boolean
	local kind = type(a)
	if kind ~= "table" then
		return a == b or (a ~= a and b ~= b)
	end
	if type(b) == "table" and (table.isfrozen(a) or getmetatable(a) ~= nil) then
		return a == b
	end
	return false
end

local function castToState(target: any): any?
	if type(target) == "table" and target.type == "State" then
		return target
	end
	return nil
end

Nodes.tracker = nil :: { [any]: boolean }?

local function peek(target: any): any
	local state = castToState(target)
	if state then
		local tracker = Nodes.tracker
		if tracker then
			tracker[state] = true
		end
		Graph.evaluate(state, false)
		return state._value
	end
	return target
end

Nodes.isSimilar = isSimilar
Nodes.castToState = castToState
Nodes.peek = peek

local function read(self: any): any
	local listener = Graph.listener
	if listener then
		return listener(self)
	end
	return peek(self)
end

Nodes.read = read

local function checkScope(scope: any, name: string, usage: string)
	if type(scope) ~= "table" or scope.type == "State" then
		error(`{name} needs a scope as its first argument. Write {usage}`, 3)
	end
end

Nodes.checkScope = checkScope

local function trace(message: any): string
	return debug.traceback(tostring(message), 2)
end

local function detach(self: any)
	for dependency in self.dependencySet do
		dependency.dependentSet[self] = nil
		self.dependencySet[dependency] = nil
	end
end

local ValueClass = {}
ValueClass.__index = ValueClass
ValueClass.type = "State"
ValueClass.kind = "Value"
ValueClass.timeliness = "lazy"
ValueClass.__call = function(self: any, ...: any): any
	if select("#", ...) == 0 then
		return read(self)
	end
	return self:set((...))
end

function Nodes.Value(scope: any, initial: any): any
	checkScope(scope, "Value", "scope:Value(initialValue)")
	local self = setmetatable({
		createdAt = Graph.nextId(),
		dependencySet = {},
		dependentSet = {},
		lastChange = Graph.stamp(),
		validity = "valid",
		scope = scope,
		_value = initial,
	}, ValueClass)
	table.insert(scope, function()
		self.scope = nil
	end)
	return self
end

function ValueClass.set(self: any, newValue: any): any
	if not isSimilar(self._value, newValue) then
		self._value = newValue
		Graph.change(self)
	end
	return newValue
end

function ValueClass._evaluate(_self: any): boolean
	return true
end

local ComputedClass = {}
ComputedClass.__index = ComputedClass
ComputedClass.type = "State"
ComputedClass.kind = "Computed"
ComputedClass.timeliness = "lazy"
ComputedClass.__call = read

function Nodes.Computed(scope: any, processor: (any, any) -> any): any
	checkScope(scope, "Computed", "scope:Computed(function(use, scope) ... end)")
	local self = setmetatable({
		createdAt = Graph.nextId(),
		dependencySet = {},
		dependentSet = {},
		lastChange = nil,
		validity = "invalid",
		scope = scope,
		_value = nil,
		_inner = nil,
		_processor = processor,
	}, ComputedClass)
	table.insert(scope, function()
		self.scope = nil
		detach(self)
		if self._inner then
			Scope.doCleanup(self._inner)
			self._inner = nil
		end
	end)
	return self
end

function ComputedClass._evaluate(self: any): boolean
	if self.scope == nil then
		return false
	end
	local inner = Scope.deriveScope(self.scope)
	local function use(target: any): any
		local state = castToState(target)
		if state then
			Graph.depend(self, state)
		end
		return peek(target)
	end
	local outer = Graph.listener
	Graph.listener = use
	local ok, result = xpcall(self._processor, trace, use, inner)
	Graph.listener = outer
	if ok then
		local similar = isSimilar(self._value, result)
		if self._inner then
			Scope.doCleanup(self._inner)
		end
		self._inner = if next(inner) ~= nil then inner else nil
		self._value = result
		return not similar
	end
	Scope.doCleanup(inner)
	Graph.report(`error in a Computed: {result}`)
	return false
end

local ObserverClass = {}
ObserverClass.__index = ObserverClass
ObserverClass.type = "Observer"
ObserverClass.timeliness = "eager"

function Nodes.Observer(scope: any, watching: any): any
	checkScope(scope, "Observer", "scope:Observer(watching)")
	if watching == nil then
		error("Observer needs a state object to watch. Write scope:Observer(watching)", 2)
	end
	local self = setmetatable({
		createdAt = Graph.nextId(),
		dependencySet = {},
		dependentSet = {},
		lastChange = nil,
		validity = "invalid",
		scope = scope,
		_watching = castToState(watching),
		_listeners = {},
		_nextListener = 0,
	}, ObserverClass)
	table.insert(scope, function()
		self.scope = nil
		detach(self)
	end)
	Graph.evaluate(self, true)
	return self
end

function ObserverClass.onChange(self: any, callback: () -> ()): () -> ()
	self._nextListener += 1
	local id = self._nextListener
	table.insert(self._listeners, { Id = id, Callback = callback })
	return function()
		for index, listener in self._listeners do
			if listener.Id == id then
				table.remove(self._listeners, index)
				return
			end
		end
	end
end

function ObserverClass.onBind(self: any, callback: () -> ()): () -> ()
	callback()
	return self:onChange(callback)
end

function ObserverClass._evaluate(self: any): boolean
	if self._watching then
		Graph.depend(self, self._watching)
	end
	local listeners = table.clone(self._listeners)
	for _, listener in listeners do
		local ok, message = xpcall(listener.Callback, trace)
		if not ok then
			Graph.report(`error in an Observer callback: {message}`)
		end
	end
	return true
end

local DisassemblyClass = {}
DisassemblyClass.__index = DisassemblyClass
DisassemblyClass.type = "Graph"
DisassemblyClass.kind = "For.Disassembly"
DisassemblyClass.timeliness = "lazy"

local function disassembly(scope: any, input: any, construct: (any, any, any) -> any): any
	local self = setmetatable({
		createdAt = Graph.nextId(),
		dependencySet = {},
		dependentSet = {},
		lastChange = nil,
		validity = "invalid",
		scope = scope,
		_input = input,
		_construct = construct,
		_subObjects = {},
	}, DisassemblyClass)
	table.insert(scope, function()
		self.scope = nil
		detach(self)
		for _, subObject in self._subObjects do
			if subObject.Scope then
				Scope.doCleanup(subObject.Scope)
				subObject.Scope = nil
			end
		end
	end)
	return self
end

function DisassemblyClass.populate(self: any, use: (any) -> any, output: { [any]: any })
	local minimum, maximum = math.huge, -math.huge
	local holes = false
	for _, subObject in self._subObjects do
		local key, value = subObject:output(use)
		if key == nil or value == nil then
			holes = true
		elseif output[key] ~= nil then
			Graph.report(`a For object produced the key {tostring(key)} more than once`)
		else
			output[key] = value
			if type(key) == "number" then
				minimum = math.min(minimum, key)
				maximum = math.max(maximum, key)
			end
		end
	end
	if holes and maximum >= minimum and maximum >= 1 then
		local target = 1
		for index = math.max(1, minimum), maximum do
			local value = output[index]
			if value ~= nil then
				output[index] = nil
				output[target] = value
				target += 1
			end
		end
	end
end

function DisassemblyClass._evaluate(self: any): boolean
	local inputState = castToState(self._input)
	if inputState then
		Graph.depend(self, inputState)
	end
	local pending: { [any]: any } = {}
	for key, value in peek(self._input) do
		pending[key] = value
	end

	local kept = {}
	for _, subObject in self._subObjects do
		local reused = false
		local newKey = nil
		if not subObject.RoamKeys and pending[subObject.InputKey] ~= nil then
			reused = true
			newKey = subObject.InputKey
		else
			for pendingKey, pendingValue in pending do
				reused = true
				newKey = pendingKey
				if subObject.RoamValues then
					break
				end
				if pendingValue == subObject.InputValue then
					break
				end
			end
		end
		if reused then
			local newValue = pending[newKey]
			table.insert(kept, subObject)
			if newKey ~= subObject.InputKey then
				subObject.InputKey = newKey
				subObject:invalidateKey()
			end
			if newValue ~= subObject.InputValue then
				subObject.InputValue = newValue
				subObject:invalidateValue()
			end
			pending[newKey] = nil
		elseif subObject.Scope then
			Scope.doCleanup(subObject.Scope)
			subObject.Scope = nil
		end
	end

	local fresh = {}
	for key, value in pending do
		table.insert(fresh, { Key = key, Value = value })
	end
	table.sort(fresh, function(a, b)
		local ak, bk = a.Key, b.Key
		if type(ak) == "number" and type(bk) == "number" then
			return ak < bk
		end
		return tostring(ak) < tostring(bk)
	end)
	for _, entry in fresh do
		local subScope = Scope.deriveScope(self.scope)
		table.insert(kept, self._construct(subScope, entry.Key, entry.Value))
	end
	self._subObjects = kept
	return true
end

local ForClass = {}
ForClass.__index = ForClass
ForClass.type = "State"
ForClass.kind = "For"
ForClass.timeliness = "lazy"
ForClass.__call = read

local function For(scope: any, input: any, construct: (any, any, any) -> any): any
	local self = setmetatable({
		createdAt = Graph.nextId(),
		dependencySet = {},
		dependentSet = {},
		lastChange = nil,
		validity = "invalid",
		scope = scope,
		_value = {},
		_disassembly = disassembly(scope, input, construct),
	}, ForClass)
	table.insert(scope, function()
		self.scope = nil
		detach(self)
	end)
	return self
end

function ForClass._evaluate(self: any): boolean
	if self.scope == nil then
		return false
	end
	Graph.depend(self, self._disassembly)
	table.clear(self._value)
	self._disassembly:populate(function(target: any): any
		local state = castToState(target)
		if state then
			Graph.depend(self, state)
		end
		return peek(target)
	end, self._value)
	return true
end

local function subObject(
	scope: any,
	key: any,
	value: any,
	mode: string,
	processor: (...any) -> ...any
): any
	local inputKey = if mode ~= "values" then Nodes.Value(scope, key) else nil
	local inputValue = if mode ~= "keys" then Nodes.Value(scope, value) else nil
	local output = Nodes.Computed(scope, function(use, inner)
		local currentKey = if inputKey then use(inputKey) else nil
		local currentValue = if inputValue then use(inputValue) else nil
		local ok, first, second
		if mode == "values" then
			ok, first = xpcall(processor, trace, use, inner, currentValue)
			second = first
			first = nil
		elseif mode == "keys" then
			ok, first = xpcall(processor, trace, use, inner, currentKey)
		else
			ok, first, second = xpcall(processor, trace, use, inner, currentKey, currentValue)
		end
		if ok then
			return { Key = first, Value = second }
		end
		Graph.report(
			`error while processing {tostring(currentKey)} = {tostring(currentValue)}: {first}`
		)
		Scope.doCleanup(inner)
		return { Key = nil, Value = nil }
	end)

	local record = {
		Scope = scope,
		InputKey = key,
		InputValue = value,
		RoamKeys = mode == "values",
		RoamValues = mode == "keys",
	}
	function record.invalidateKey()
		if inputKey then
			inputKey:set(record.InputKey)
		end
	end
	function record.invalidateValue()
		if inputValue then
			inputValue:set(record.InputValue)
		end
	end
	function record.output(_, use)
		local pair = use(output)
		if mode == "values" then
			return record.InputKey, pair.Value
		elseif mode == "keys" then
			return pair.Key, record.InputValue
		end
		return pair.Key, pair.Value
	end
	return record
end

function Nodes.ForValues(scope: any, input: any, processor: (any, any, any) -> any): any
	checkScope(scope, "ForValues", "scope:ForValues(table, function(use, scope, value) ... end)")
	return For(scope, input, function(subScope, key, value)
		return subObject(subScope, key, value, "values", processor)
	end)
end

function Nodes.ForKeys(scope: any, input: any, processor: (any, any, any) -> any): any
	checkScope(scope, "ForKeys", "scope:ForKeys(table, function(use, scope, key) ... end)")
	return For(scope, input, function(subScope, key, value)
		return subObject(subScope, key, value, "keys", processor)
	end)
end

function Nodes.ForPairs(scope: any, input: any, processor: (any, any, any, any) -> (any, any)): any
	checkScope(scope, "ForPairs", "scope:ForPairs(table, function(use, scope, key, value) ... end)")
	return For(scope, input, function(subScope, key, value)
		return subObject(subScope, key, value, "pairs", processor)
	end)
end

local MAIN_THREAD = {}

local ContextualClass = {}
ContextualClass.__index = ContextualClass
ContextualClass.type = "Contextual"

function Nodes.Contextual(default: any): any
	return setmetatable({
		_values = setmetatable({}, { __mode = "k" }),
		_default = default,
	}, ContextualClass)
end

function ContextualClass.now(self: any): any
	local entry = self._values[coroutine.running() or MAIN_THREAD]
	if entry == nil then
		return self._default
	end
	return entry.Value
end

function ContextualClass.is(self: any, value: any): any
	local methods = {}
	function methods.during(_, callback: (...any) -> any, ...: any): any
		local thread = coroutine.running() or MAIN_THREAD
		local previous = self._values[thread]
		self._values[thread] = { Value = value }
		local ok, result = xpcall(callback, trace, ...)
		self._values[thread] = previous
		if not ok then
			error(result, 0)
		end
		return result
	end
	return methods
end

return Nodes
