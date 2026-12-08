local Graph = require("./graph")
local Nodes = require("./nodes")
local Scope = require("./scope")

local Reactive = {}

local owner: any = nil

local function run(scope: any, listener: ((any) -> any)?, callback: () -> any): any
	local previousOwner, previousListener = owner, Graph.listener
	owner, Graph.listener = scope, listener
	local ok, result = xpcall(callback, function(message)
		return debug.traceback(tostring(message), 2)
	end)
	owner, Graph.listener = previousOwner, previousListener
	if not ok then
		error(result, 0)
	end
	return result
end

local function current(name: string): any
	if owner == nil then
		error(`{name} needs an owner. Call it inside root, derive, effect or App.mount`, 3)
	end
	return owner
end

function Reactive.within(scope: any, callback: () -> any): any
	return run(scope, nil, callback)
end

function Reactive.root<T>(callback: (destroy: () -> ()) -> T): (T, () -> ())
	local scope = {}
	local alive = true
	local function destroy()
		if alive then
			alive = false
			Scope.doCleanup(scope)
		end
	end
	local result = run(scope, nil, function()
		return callback(destroy)
	end)
	return result, destroy
end

function Reactive.source(initial: any): any
	return Nodes.Value(current("source"), initial)
end

function Reactive.derive(compute: () -> any): any
	return Nodes.Computed(current("derive"), function(use, inner)
		return run(inner, use, compute)
	end)
end

function Reactive.effect(callback: () -> ())
	local scope = current("effect")
	local computed = Nodes.Computed(scope, function(use, inner)
		run(inner, use, callback)
		return nil
	end)
	Nodes.Observer(scope, computed)
end

function Reactive.cleanup(task: any)
	table.insert(current("cleanup"), task)
end

function Reactive.untrack<T>(callback: () -> T): T
	return run(owner, nil, callback)
end

return Reactive
