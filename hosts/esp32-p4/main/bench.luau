local started = os.clock()
local rows = {}
for pass = 1, 50 do
	for index = 1, 200 do
		rows[index] = { X = 0, Y = index * 20 + pass, Width = 480, Height = 20, Label = `row {index}` }
	end
end
local sum = 0
for _, row in rows do
	sum += row.Y
end
return sum, os.clock() - started
