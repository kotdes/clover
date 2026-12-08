local Profile = {}

local totals: { [string]: number } = {}
local order: { string } = {}
local frames = 0

function Profile.add(name: string, seconds: number)
	if totals[name] == nil then
		totals[name] = 0
		table.insert(order, name)
	end
	totals[name] += seconds
end

function Profile.frame()
	frames += 1
end

function Profile.reset()
	totals = {}
	order = {}
	frames = 0
end

function Profile.report(): string
	local lines = {}
	local sum = 0
	for _, name in order do
		local milliseconds = totals[name] / math.max(frames, 1) * 1000
		sum += milliseconds
		table.insert(lines, string.format("  %-12s %6.2f ms", name, milliseconds))
	end
	table.insert(lines, string.format("  %-12s %6.2f ms", "total", sum))
	return table.concat(lines, "\n")
end

return Profile
