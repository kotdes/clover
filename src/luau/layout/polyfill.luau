local Array = {}

function Array.splice(array, start, deleteCount, ...)
	local items = { ... }
	if deleteCount == nil then
		deleteCount = #array - start + 1
	end
	for _ = 1, deleteCount do
		if start <= #array then
			table.remove(array, start)
		end
	end
	for offset, item in items do
		table.insert(array, start + offset - 1, item)
	end
end

function Array.indexOf(array, value)
	return table.find(array, value) or -1
end

local Boolean = {}

function Boolean.toJSBoolean(value)
	return not (value == nil or value == false or value == 0 or value == "" or value ~= value)
end

local Number = {
	MAX_SAFE_INTEGER = 2 ^ 53 - 1,
}

function Number.isNaN(value)
	return value ~= value
end

local String = {}

function String.substr(value, position, length)
	return string.sub(value, position, if length then position + length - 1 else nil)
end

local Object = {}

function Object.assign(target, ...)
	for _, source in { ... } do
		for key, value in source do
			target[key] = value
		end
	end
	return target
end

local Error = {}
Error.__index = Error
Error.__tostring = function(self)
	return self.message
end

function Error.new(message)
	return setmetatable({ message = message }, Error)
end

local console = {
	log = print,
	error = warn,
}

local function instanceof(value, class)
	local meta = getmetatable(value)
	while meta do
		if meta == class or meta.__index == class then
			return true
		end
		local parent = if type(meta.__index) == "table" then getmetatable(meta.__index) else nil
		meta = parent
	end
	return false
end

return {
	Array = Array,
	Boolean = Boolean,
	Number = Number,
	String = String,
	Object = Object,
	Error = Error,
	console = console,
	instanceof = instanceof,
}
