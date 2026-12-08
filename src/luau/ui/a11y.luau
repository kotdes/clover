local A11y = {}

local nodeIds: { [any]: number } = setmetatable({}, { __mode = "k" }) :: any
local nextId = 1

local function idFor(item: any): number
	local id = nodeIds[item]
	if id == nil then
		id = nextId
		nextId += 1
		nodeIds[item] = id
	end
	return id
end

local LABEL_ROLES: { [string]: boolean } = {
	Button = true,
	Link = true,
	CheckBox = true,
	RadioButton = true,
	Switch = true,
	Tab = true,
	MenuItem = true,
	ListItem = true,
	Heading = true,
}

local function collectText(item: any, out: { string })
	local spec = item.spec
	if spec.Visible == false or spec.AccessibleHidden == true then
		return
	end
	if item.class == "Text" and type(spec.Text) == "string" and spec.Text ~= "" then
		table.insert(out, spec.Text)
	end
	for _, child in item.children do
		collectText(child, out)
	end
end

local function isSemantic(item: any): boolean
	local spec = item.spec
	if spec.Role == "None" then
		return false
	end
	if
		spec.Role ~= nil
		or spec.AccessibleLabel ~= nil
		or spec.AccessibleDescription ~= nil
		or (spec.AccessibleLive ~= nil and spec.AccessibleLive ~= "Off")
		or spec.Focusable == true
		or spec.TextInput == true
	then
		return true
	end
	if item.class == "Text" and type(spec.Text) == "string" and spec.Text ~= "" then
		return true
	end
	local handlers = item.element.Handlers
	if handlers.Click ~= nil or handlers.Activated ~= nil then
		return true
	end
	return false
end

local function inferRole(item: any): string
	local spec = item.spec
	if spec.Role ~= nil then
		return spec.Role
	end
	if spec.TextInput == true then
		return "TextInput"
	end
	if item.class == "Text" then
		return "Text"
	end
	if item.class == "ImageLabel" then
		return "Image"
	end
	local handlers = item.element.Handlers
	if handlers.Click ~= nil or handlers.Activated ~= nil then
		return "Button"
	end
	return "Group"
end

local function inferLabel(item: any, role: string): string?
	local spec = item.spec
	if spec.AccessibleLabel ~= nil then
		return spec.AccessibleLabel
	end
	if item.class == "Text" and type(spec.Text) == "string" then
		return spec.Text
	end
	if LABEL_ROLES[role] then
		local parts = {}
		collectText(item, parts)
		if #parts > 0 then
			return table.concat(parts, " ")
		end
	end
	return nil
end

function A11y.new()
	local byId: { [number]: any } = {}
	local liveSnapshots: { [number]: string } = {}
	local lastSignature = ""

	local instance: any = {
		tree = { Root = nil, Focused = nil, Nodes = {} },
		announcements = {},
		onAnnounce = nil :: ((string, boolean) -> ())?,
	}

	function instance.announce(_self: any, message: string, assertive: boolean?)
		if type(message) ~= "string" or message == "" then
			return
		end
		local urgent = assertive == true
		table.insert(instance.announcements, { Message = message, Assertive = urgent })
		if #instance.announcements > 32 then
			table.remove(instance.announcements, 1)
		end
		if instance.onAnnounce then
			instance.onAnnounce(message, urgent)
		end
		if Clover and Clover.a11y and Clover.a11y.announce then
			Clover.a11y.announce(message, urgent)
		end
	end

	function instance.build(_self: any, scene: any, focusedItem: any?)
		table.clear(byId)
		local nodes: { any } = {}
		local focusedId: number? = nil

		local function visit(item: any, parentId: number?): { number }
			local spec = item.spec
			if spec.Visible == false or spec.AccessibleHidden == true then
				return {}
			end
			if not isSemantic(item) then
				local lifted = {}
				for _, child in item.children do
					for _, cid in visit(child, parentId) do
						table.insert(lifted, cid)
					end
				end
				return lifted
			end

			local id = idFor(item)
			byId[id] = item
			local role = inferRole(item)
			local label = inferLabel(item, role)
			local state = spec.AccessibleState
			local disabled = state ~= nil and state.Disabled == true
			local focused = item == focusedItem
			if focused then
				focusedId = id
			end
			local bounds = item.bounds or { X = 0, Y = 0, Width = 0, Height = 0 }
			local node: any = {
				Id = id,
				Role = role,
				Label = label,
				Description = spec.AccessibleDescription,
				Value = if spec.AccessibleValue ~= nil then tostring(spec.AccessibleValue) else nil,
				Bounds = { X = bounds.X, Y = bounds.Y, Width = bounds.Width, Height = bounds.Height },
				Focused = focused,
				Focusable = spec.Focusable == true and not disabled,
				Disabled = disabled,
				Checked = if state then state.Checked else nil,
				Selected = if state then state.Selected else nil,
				Expanded = if state then state.Expanded else nil,
				HeadingLevel = spec.HeadingLevel,
				Live = spec.AccessibleLive,
				State = if state then table.clone(state) else nil,
				Parent = parentId,
				Children = {},
			}
			table.insert(nodes, node)
			for _, child in item.children do
				for _, cid in visit(child, id) do
					table.insert(node.Children, cid)
				end
			end
			return { id }
		end

		local rootItem = if scene.rootItem then scene.rootItem() else nil
		local topIds = if rootItem then visit(rootItem, nil) else {}
		local rootId: number? = nil
		if #topIds == 1 then
			rootId = topIds[1]
		elseif #topIds > 1 then
			rootId = 0
			local rootBounds = if rootItem and rootItem.bounds
				then rootItem.bounds
				else { X = 0, Y = 0, Width = 0, Height = 0 }
			table.insert(nodes, 1, {
				Id = 0,
				Role = "Region",
				Bounds = {
					X = rootBounds.X,
					Y = rootBounds.Y,
					Width = rootBounds.Width,
					Height = rootBounds.Height,
				},
				Focused = false,
				Focusable = false,
				Disabled = false,
				Parent = nil,
				Children = topIds,
			})
			for _, n in nodes do
				if n.Id ~= 0 and n.Parent == nil then
					n.Parent = 0
				end
			end
		end

		local tree = { Root = rootId, Focused = focusedId, Nodes = nodes }
		instance.tree = tree
		return tree
	end

	function instance.sync(_self: any, scene: any, focusedItem: any?)
		local tree = instance:build(scene, focusedItem)
		local seen: { [number]: boolean } = {}
		local parts = { tostring(tree.Focused or "") }
		for _, node in tree.Nodes do
			seen[node.Id] = true
			if node.Live == "Polite" or node.Live == "Assertive" then
				local text = node.Label or ""
				local prev = liveSnapshots[node.Id]
				if prev ~= nil and prev ~= text and text ~= "" then
					instance:announce(text, node.Live == "Assertive")
				end
				liveSnapshots[node.Id] = text
			end
			table.insert(
				parts,
				`{node.Id}:{node.Role}:{node.Label or ""}:{node.Description or ""}:{node.Value or ""}:{node.Checked or ""}:{tostring(node.Selected)}:{tostring(node.Expanded)}:{tostring(node.Focusable)}:{tostring(node.HeadingLevel)}:{if node.Focused then 1 else 0}:{if node.Disabled then 1 else 0}:{node.Bounds.X},{node.Bounds.Y},{node.Bounds.Width},{node.Bounds.Height}:{table.concat(node.Children, ",")}`
			)
		end
		for id in liveSnapshots do
			if not seen[id] then
				liveSnapshots[id] = nil
			end
		end
		local sig = table.concat(parts, "|")
		if sig ~= lastSignature then
			lastSignature = sig
			if Clover and Clover.a11y and Clover.a11y.update then
				Clover.a11y.update(tree)
			end
		end
	end

	function instance.handleAction(_self: any, input: any, event: any): boolean
		local item = byId[event.Id]
		if item == nil then
			return false
		end
		local action = event.Text
		if action == "Press" then
			input:activate(item)
		elseif action == "Focus" then
			input:setFocus(item)
		elseif action == "Increment" then
			input:sendKey(item, "ArrowRight", "ArrowRight")
		elseif action == "Decrement" then
			input:sendKey(item, "ArrowLeft", "ArrowLeft")
		end
		return true
	end

	return instance
end

return A11y
