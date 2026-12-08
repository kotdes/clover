local Animation = require("./animation")
local Easing = require("./easing")
local Graph = require("./graph")
local Nodes = require("./nodes")
local Scope = require("./scope")

local State = {}

State.Value = Nodes.Value
State.Computed = Nodes.Computed
State.Observer = Nodes.Observer
State.ForValues = Nodes.ForValues
State.ForKeys = Nodes.ForKeys
State.ForPairs = Nodes.ForPairs
State.Contextual = Nodes.Contextual
State.Spring = Animation.Spring
State.Tween = Animation.Tween

State.peek = Nodes.peek
State.isState = function(value: any): boolean
	return Nodes.castToState(value) ~= nil
end

State.scoped = Scope.scoped
State.innerScope = Scope.innerScope
State.deriveScope = Scope.deriveScope
State.doCleanup = Scope.doCleanup

State.Easing = Easing

function State.step(dt: number)
	Animation.step(dt)
end

function State.isAnimating(): boolean
	return Animation.isAnimating()
end

function State.version(): number
	return Graph.version
end

function State.onError(handler: ((string) -> ())?)
	Graph.hooks.error = handler
end

function State.onChange(handler: (() -> ())?)
	Graph.hooks.changed = handler
end

function State.reset()
	Animation.reset()
	Graph.hooks.error = nil
	Graph.hooks.changed = nil
end

return State
