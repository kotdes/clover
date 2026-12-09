local Fonts = {}

export type Source = string | { [string]: any }

type Entry = {
	Source: Source,
	Options: { [string]: any }?,
}

local entries: { [string]: Entry } = {}
local loaded: { [string]: number } = {}
local fallbackNames: { string } = {}
local defaultName: string? = nil

local function load(entry: Entry, weight: number?): number
	local source = entry.Source
	if type(source) == "string" then
		local options = if entry.Options then table.clone(entry.Options) else {}
		options.Fallback = nil
		if weight then
			options.Weight = weight
		end
		return Clover.loadFont(source, options)
	end
	local spec = table.clone(source)
	if weight then
		spec.Weight = weight
	end
	return Clover.loadFont(spec)
end

local function resolve(name: string, weight: number?): number
	local entry = entries[name]
	if entry == nil then
		error(`there is no font named "{name}"`, 3)
	end
	local key = `{name}|{weight or "default"}`
	local id = loaded[key]
	if id == nil then
		id = load(entry, weight)
		loaded[key] = id
	end
	return id
end

function Fonts.add(name: string, source: Source, options: { [string]: any }?): number
	local previous = entries[name]
	entries[name] = { Source = source, Options = options }
	for key in loaded do
		if string.sub(key, 1, #name + 1) == `{name}|` then
			loaded[key] = nil
		end
	end
	local ok, result = pcall(resolve, name, nil)
	if not ok then
		entries[name] = previous
		error(result, 2)
	end
	if defaultName == nil then
		defaultName = name
	end
	return result
end

function Fonts.setDefault(name: string)
	if entries[name] == nil then
		error(`there is no font named "{name}"`, 2)
	end
	defaultName = name
end

function Fonts.fallback(names: { string })
	for _, name in names do
		if entries[name] == nil then
			error(`there is no font named "{name}"`, 2)
		end
	end
	fallbackNames = table.clone(names)
end

function Fonts.get(name: string?, weight: number?): number
	local key = name or defaultName
	if key == nil then
		error("no font has been added. Call Fonts.add(name, path) first", 2)
	end
	return resolve(key, weight)
end

function Fonts.chain(name: string?, weight: number?): (number, { number })
	local primary = Fonts.get(name, weight)
	local chain = {}
	
	local key = (name or defaultName) :: string
	local own = entries[key] and entries[key].Options and (entries[key].Options :: any).Fallback
	for _, fallback in own or fallbackNames do
		if fallback ~= key then
			table.insert(chain, resolve(fallback, weight))
		end
	end
	return primary, chain
end

function Fonts.preload(name: string, weights: { number })
	for _, weight in weights do
		resolve(name, weight)
	end
end

local PLATFORM_FALLBACKS: { [string]: { { Name: string, Family: string } } } = {
	macos = {
		{ Name = "Hiragino Sans", Family = "Hiragino Sans" },
		{ Name = "PingFang SC", Family = "PingFang SC" },
		{ Name = "Apple SD Gothic Neo", Family = "Apple SD Gothic Neo" },
		{ Name = "Arial Hebrew", Family = "Arial Hebrew" },
		{ Name = "Geeza Pro", Family = "Geeza Pro" },
		{ Name = "Kohinoor Devanagari", Family = "Kohinoor Devanagari" },
		{ Name = "Thonburi", Family = "Thonburi" },
		{ Name = "Apple Color Emoji", Family = "Apple Color Emoji" },
	},
	windows = {
		{ Name = "Segoe UI Symbol", Family = "Segoe UI Symbol" },
		{ Name = "Yu Gothic UI", Family = "Yu Gothic UI" },
		{ Name = "Microsoft YaHei UI", Family = "Microsoft YaHei UI" },
		{ Name = "Segoe UI Emoji", Family = "Segoe UI Emoji" },
	},
	linux = {
		{ Name = "Noto Sans", Family = "Noto Sans" },
		{ Name = "Noto Sans CJK SC", Family = "Noto Sans CJK SC" },
		{ Name = "Noto Color Emoji", Family = "Noto Color Emoji" },
	},
}

function Fonts.systemFallback(): { string }
	local previousDefault = defaultName
	local platform = Clover and Clover.system and Clover.system.Platform or "macos"
	local candidates = PLATFORM_FALLBACKS[platform] or {}
	local registered = {}
	for _, entry in candidates do
		if entries[entry.Name] ~= nil then
			table.insert(registered, entry.Name)
		else
			local ok = pcall(Fonts.add, entry.Name, { Family = entry.Family })
			if ok then
				table.insert(registered, entry.Name)
			end
		end
	end
	if #registered > 0 then
		Fonts.fallback(registered)
	end
	if previousDefault == nil then
		defaultName = nil
	end
	return registered
end

return Fonts
