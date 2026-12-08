local Icons = {}

local directory = "../assets/icons"
local aliases: { [string]: string } = { home = "house" }
local ids: { [string]: number? } = {}

function Icons.setDirectory(path: string)
	directory = path
	table.clear(ids)
end

local generators: { [string]: (number) -> string } = {}

function Icons.generator(name: string, build: (number) -> string)
	generators[name] = build
end

function Icons.id(name: string): number?
	local base, step = string.match(name, "^(.-)@(%d+)$")
	if base then
		local cached = ids[name]
		if cached ~= nil then
			return cached
		end
		local build = generators[base]
		if build == nil then
			error(`there is no icon generator named "{base}"`, 0)
		end
		local id = Clover.loadIconSvg(name, build(tonumber(step) :: number))
		ids[name] = id
		return id
	end
	local resolved = aliases[name] or name
	local cached = ids[resolved]
	if cached ~= nil then
		return cached
	end
	local ok, id = pcall(Clover.loadIcon, `{directory}/{resolved}.svg`)
	if not ok then
		ids[resolved] = nil
		error(`the icon "{name}" could not be loaded: {id}`, 0)
	end
	ids[resolved] = id
	return id
end

return Icons
