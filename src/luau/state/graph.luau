local Graph = {}

export type Node = {
	kind: string,
	timeliness: "lazy" | "eager",
	validity: "valid" | "invalid" | "busy",
	dependencySet: { [Node]: boolean },
	dependentSet: { [Node]: boolean },
	lastChange: number?,
	createdAt: number,
	[any]: any,
}

local ticks = 0
local created = 0

local function byCreation(a: Node, b: Node): boolean
	return a.createdAt < b.createdAt
end

Graph.version = 0

Graph.listener = nil :: ((any) -> any)?

Graph.hooks = {
	changed = nil :: (() -> ())?,
	error = nil :: ((string) -> ())?,
}

function Graph.nextId(): number
	created += 1
	return created
end

function Graph.report(message: string)
	local handler = Graph.hooks.error
	if handler then
		handler(message)
	else
		warn(message)
	end
end

local function evaluate(target: Node, force: boolean): boolean
	if target.validity == "busy" then
		error("a state object depends on itself, directly or through other state objects", 0)
	end
	local first = target.lastChange == nil
	local invalid = target.validity == "invalid"
	if not (first or invalid or force) then
		return false
	end

	local needsComputation = first or force
	if not needsComputation then
		for dependency in target.dependencySet do
			evaluate(dependency, false)
			if (dependency.lastChange :: number) > (target.lastChange :: number) then
				needsComputation = true
				break
			end
		end
	end

	local changed = false
	if needsComputation then
		for dependency in target.dependencySet do
			dependency.dependentSet[target] = nil
			target.dependencySet[dependency] = nil
		end
		target.validity = "busy"
		local outer = Graph.listener
		Graph.listener = nil
		local ok, result = pcall(target._evaluate, target)
		Graph.listener = outer
		if not ok then
			target.validity = "valid"
			error(result, 0)
		end
		changed = result or first
	end
	if changed then
		ticks += 1
		target.lastChange = ticks
	end
	target.validity = "valid"
	return changed
end

Graph.evaluate = evaluate

function Graph.depend(dependent: Node, dependency: Node)
	evaluate(dependency, false)
	dependency.dependentSet[dependent] = true
	dependent.dependencySet[dependency] = true
end

function Graph.stamp(): number
	ticks += 1
	return ticks
end

function Graph.change(target: Node)
	if target.validity == "busy" then
		error("a state object changed while it was being evaluated", 0)
	end
	if not evaluate(target, true) then
		return
	end
	Graph.version += 1
	local hook = Graph.hooks.changed
	if hook then
		hook()
	end

	local searchNow: { Node } = { target }
	local searchNext: { Node } = {}
	local eager: { Node } = {}
	repeat
		local done = true
		for _, searched in searchNow do
			for dependent in searched.dependentSet do
				if dependent.validity == "valid" then
					done = false
					dependent.validity = "invalid"
					table.insert(searchNext, dependent)
					if dependent.timeliness == "eager" then
						table.insert(eager, dependent)
					end
				elseif dependent.validity == "busy" then
					error(
						"a state object changed while one of its dependents was being evaluated",
						0
					)
				end
			end
		end
		searchNow, searchNext = searchNext, searchNow
		table.clear(searchNext)
	until done

	if #eager > 1 then
		table.sort(eager, byCreation)
	end
	for _, node in eager do
		evaluate(node, false)
	end
end

return Graph
