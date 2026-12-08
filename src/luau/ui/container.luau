local Container = {}

function Container.new(scope: any, breakpoints: { [string]: number })
	local size = scope:Value({ X = 0, Y = 0 })
	local name = scope:Computed(function(use)
		local width = use(size).X
		local best, widest = "Base", -1
		for label, from in breakpoints do
			if width >= from and from > widest then
				best, widest = label, from
			end
		end
		return best
	end)
	return { Size = size, Name = name }
end

return Container
