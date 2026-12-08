local System = {}

local waiting: { [number]: (any) -> () } = {}

function System.available(): boolean
	return Clover ~= nil and Clover.dialogs ~= nil
end

local function start(starter: string, options: any?, callback: (any) -> ()): number?
	local dialogs = Clover and Clover.dialogs
	if dialogs == nil then
		callback(nil)
		return nil
	end
	local id = dialogs[starter](options)
	waiting[id] = callback
	return id
end

function System.openFile(options: any?, callback: (paths: { string }?) -> ()): number?
	return start("openFile", options, function(event)
		callback(if event and event.Flag then event.Items else nil)
	end)
end

function System.openFolder(options: any?, callback: (path: string?) -> ()): number?
	return start("openFolder", options, function(event)
		callback(if event and event.Flag then event.Items[1] else nil)
	end)
end

function System.saveFile(options: any?, callback: (path: string?) -> ()): number?
	return start("saveFile", options, function(event)
		callback(if event and event.Flag then event.Items[1] else nil)
	end)
end

function System.message(options: any, callback: ((button: string?) -> ())?): number?
	return start("message", options, function(event)
		if callback then
			callback(if event then event.Text else nil)
		end
	end)
end

local closeHandler: (() -> boolean?)? = nil
local handlers: { [string]: ((any) -> ())? } = {}

function System.on(name: string, handler: ((any) -> ())?)
	handlers[name] = handler
end

function System.hasHandler(name: string): boolean
	return handlers[name] ~= nil
end

function System.onClose(handler: (() -> boolean?)?)
	closeHandler = handler
	if Clover and Clover.interceptClose then
		Clover.interceptClose(handler ~= nil)
	end
end

function System.quit()
	if Clover and Clover.exit then
		Clover.exit()
	end
end

local actions: { [string]: () -> () } = {}
local contextActions: { [string]: () -> () } = {}
local injector: ((events: { any }) -> ())? = nil

function System.setInjector(callback: ((events: { any }) -> ())?)
	injector = callback
end

local EDIT_ROLES = {
	Undo = { Title = "Undo", Key = "z" },
	Redo = { Title = "Redo", Key = "z", Shift = true },
	Cut = { Title = "Cut", Key = "x" },
	Copy = { Title = "Copy", Key = "c" },
	Paste = { Title = "Paste", Key = "v" },
	SelectAll = { Title = "Select All", Key = "a" },
}

local function press(role: { Key: string, Shift: boolean? })
	if injector == nil then
		return
	end
	local modifiers = { Shift = role.Shift == true, Ctrl = true, Alt = false, Meta = false }
	local base = { Key = role.Key, Code = "Key" .. string.upper(role.Key), Repeat = false, Modifiers = modifiers, Time = 0 }
	local up = table.clone(base)
	up.Kind = "KeyUp"
	local down = table.clone(base)
	down.Kind = "KeyDown"
	injector({ down })
	injector({ up })
end

local counter = 0

local function prepareInto(items: { any }, target: { [string]: () -> () }, prefix: string): { any }
	local out = {}
	for _, entry in items do
		local copy = table.clone(entry)
		if entry.Items then
			copy.Items = prepareInto(entry.Items, target, prefix)
		elseif entry.Role and EDIT_ROLES[entry.Role] then
			local role = EDIT_ROLES[entry.Role]
			copy.Role = nil
			copy.Id = "role:" .. entry.Role
			copy.Title = entry.Title or role.Title
			copy.Shortcut = nil
			target[copy.Id] = function()
				press(role)
			end
		elseif entry.OnClick then
			counter += 1
			copy.Id = entry.Id or `{prefix}:{counter}`
			copy.OnClick = nil
			target[copy.Id] = entry.OnClick
		end
		table.insert(out, copy)
	end
	return out
end

function System.setMenus(items: { any })
	local menus = Clover and Clover.menus
	if menus == nil then
		return false
	end
	table.clear(actions)
	table.clear(contextActions)
	menus.set(prepareInto(items, actions, "item"))
	return true
end

function System.showContextMenu(items: { any }, x: number?, y: number?): boolean
	local menus = Clover and Clover.menus
	if menus == nil or menus.popup == nil then
		return false
	end
	table.clear(contextActions)
	menus.popup(prepareInto(items, contextActions, "ctx"), x, y)
	return true
end

function System.setTitle(title: string): boolean
	if Clover and Clover.window and Clover.window.setTitle then
		Clover.window.setTitle(title)
		return true
	end
	return false
end

function System.setSize(width: number, height: number): boolean
	if Clover and Clover.window and Clover.window.setSize then
		Clover.window.setSize(width, height)
		return true
	end
	return false
end

function System.setPosition(x: number, y: number): boolean
	if Clover and Clover.window and Clover.window.setPosition then
		Clover.window.setPosition(x, y)
		return true
	end
	return false
end

function System.setVisible(visible: boolean): boolean
	if Clover and Clover.window and Clover.window.setVisible then
		Clover.window.setVisible(visible)
		return true
	end
	return false
end

function System.showWindow(): boolean
	return System.setVisible(true)
end

function System.hideWindow(): boolean
	return System.setVisible(false)
end

function System.setFullscreen(on: boolean): boolean
	if Clover and Clover.window and Clover.window.setFullscreen then
		Clover.window.setFullscreen(on)
		return true
	end
	return false
end

function System.setResizable(resizable: boolean): boolean
	if Clover and Clover.window and Clover.window.setResizable then
		Clover.window.setResizable(resizable)
		return true
	end
	return false
end

function System.minimize(): boolean
	if Clover and Clover.window and Clover.window.minimize then
		Clover.window.minimize()
		return true
	end
	return false
end

function System.maximize(on: boolean?): boolean
	if Clover and Clover.window and Clover.window.maximize then
		Clover.window.maximize(on)
		return true
	end
	return false
end

function System.focusWindow(): boolean
	if Clover and Clover.window and Clover.window.focus then
		Clover.window.focus()
		return true
	end
	return false
end

function System.setVibrancy(material: string?): boolean
	if Clover and Clover.window and Clover.window.setVibrancy then
		Clover.window.setVibrancy(material)
		return true
	end
	return false
end

function System.setBadge(label: string?): boolean
	if Clover and Clover.system and Clover.system.setBadge then
		Clover.system.setBadge(label)
		return true
	end
	return false
end

function System.notify(options: { Title: string, Body: string, Subtitle: string? }): boolean
	if Clover and Clover.system and Clover.system.notify then
		return Clover.system.notify(options) == true
	end
	return false
end

function System.openUrl(url: string): boolean
	if Clover and Clover.shell and Clover.shell.openUrl then
		return Clover.shell.openUrl(url) == true
	end
	return false
end

function System.standardMenus(appName: string, extra: { any }?, labels: any?): { any }
	local function label(key: string, defaultText: string): string
		if type(labels) == "function" then
			local result = labels(key, { app = appName })
			if type(result) == "string" and result ~= "" and result ~= key then
				return result
			end
		elseif type(labels) == "table" then
			local result = labels[key]
			if type(result) == "string" and result ~= "" then
				return (string.gsub(result, "{app}", function()
					return appName
				end))
			end
		end
		return defaultText
	end

	local menus = {
		{
			Title = appName,
			Items = {
				{ Role = "About", Title = label("About", `About {appName}`) },
				{ Separator = true },
				{ Role = "Services", Title = label("Services", "Services") },
				{ Separator = true },
				{ Role = "Hide", Title = label("Hide", `Hide {appName}`) },
				{ Role = "HideOthers", Title = label("HideOthers", "Hide Others") },
				{ Role = "ShowAll", Title = label("ShowAll", "Show All") },
				{ Separator = true },
				{ Role = "Quit", Title = label("Quit", `Quit {appName}`) },
			},
		},
		{
			Title = label("Edit", "Edit"),
			Items = {
				{ Role = "Undo", Title = label("Undo", "Undo") },
				{ Role = "Redo", Title = label("Redo", "Redo") },
				{ Separator = true },
				{ Role = "Cut", Title = label("Cut", "Cut") },
				{ Role = "Copy", Title = label("Copy", "Copy") },
				{ Role = "Paste", Title = label("Paste", "Paste") },
				{ Role = "SelectAll", Title = label("SelectAll", "Select All") },
			},
		},
	}
	for _, menu in (extra or {}) :: { any } do
		table.insert(menus, menu)
	end
	table.insert(menus, {
		Title = label("Window", "Window"),
		Role = "Window",
		Items = {
			{ Role = "Minimize", Title = label("Minimize", "Minimize") },
			{ Role = "Zoom", Title = label("Zoom", "Zoom") },
			{ Separator = true },
			{ Role = "BringAllToFront", Title = label("BringAllToFront", "Bring All to Front") },
		},
	})
	return menus
end

function System.dispatch(event: any): boolean
	if event.Kind ~= "Host" then
		return false
	end
	if event.Name == "CloseRequested" then
		local ok, quit = pcall(closeHandler or function()
			return true
		end)
		if not ok then
			warn(`error in the close handler: {quit}`)
			quit = true
		end
		if quit ~= false then
			System.quit()
		end
		return true
	end
	if event.Name == "MenuAction" then
		local id = event.Text or ""
		local action = contextActions[id] or actions[id]
		if action then
			local ok, message = pcall(action)
			if not ok then
				warn(`error in a menu action: {message}`)
			end
		end
		return true
	end
	local handler = handlers[event.Name]
	if handler then
		local ok, message = pcall(handler, event)
		if not ok then
			warn(`error in the handler for {event.Name}: {message}`)
		end
		return true
	end
	if event.Name == "Dialog" then
		local callback = waiting[event.Id]
		waiting[event.Id] = nil
		if callback then
			local ok, message = pcall(callback, event)
			if not ok then
				warn(`error in a dialog callback: {message}`)
			end
		end
	end
	return true
end

function System.reset()
	table.clear(waiting)
	table.clear(handlers)
	table.clear(actions)
	table.clear(contextActions)
	closeHandler = nil
	injector = nil
end

return System
