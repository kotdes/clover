local Scope = {}

local destroying: { [any]: boolean } = {}

local function merge(...: { [any]: any }): { [any]: any }
	local result = {}
	for index = 1, select("#", ...) do
		local methods = select(index, ...)
		if methods ~= nil then
			for key, value in methods do
				result[key] = value
			end
		end
	end
	return result
end

local poison = {
	__index = function(_, key)
		error(`the scope was used after it was cleaned up (reading "{tostring(key)}")`, 2)
	end,
	__newindex = function(_, key)
		error(`the scope was used after it was cleaned up (writing "{tostring(key)}")`, 2)
	end,
}

local function doCleanup(task: any)
	if destroying[task] then
		error("the same object was cleaned up twice", 0)
	end
	destroying[task] = true
	local ok, err = pcall(function()
		local kind = type(task)
		if kind == "function" then
			task()
		elseif kind == "table" then
			local destroy = rawget(task, "destroy") or (getmetatable(task) and task.destroy)
			local capital = if destroy == nil
				then (getmetatable(task) and task.Destroy) or rawget(task, "Destroy")
				else nil
			if type(destroy) == "function" then
				task:destroy()
			elseif type(capital) == "function" then
				task:Destroy()
			elseif rawget(task, 1) ~= nil then
				for index = #task, 1, -1 do
					local entry = task[index]
					task[index] = nil
					doCleanup(entry)
				end
				setmetatable(task, poison)
			end
		end
	end)
	destroying[task] = nil
	if not ok then
		error(err, 0)
	end
end

Scope.doCleanup = doCleanup

function Scope.scoped(...: { [any]: any }): any
	return setmetatable({}, { __index = merge(...) })
end

function Scope.deriveScope(existing: any, ...: { [any]: any }): any
	local metatable = getmetatable(existing)
	local derived = metatable
	if select("#", ...) > 0 and metatable ~= nil then
		derived = table.clone(metatable)
		derived.__index = merge(metatable.__index, ...)
	end
	return setmetatable({}, derived)
end

function Scope.innerScope(existing: any, ...: { [any]: any }): any
	local inner = Scope.deriveScope(existing, ...)
	table.insert(existing, inner)
	table.insert(inner, function()
		local index = table.find(existing, inner)
		if index ~= nil then
			table.remove(existing, index)
		end
	end)
	return inner
end

return Scope
