local System = require("./system")

local Images = {}

export type Image = {
	Path: string,
	Id: number?,
	Width: number?,
	Height: number?,
	Error: string?,
	Loading: boolean?,
}

local loaded: { [string]: Image } = {}
local pending: { [number]: { Image: Image, Callbacks: { (Image) -> () } } } = {}
local listening = false

local function ensureListeners()
	if listening and System.hasHandler("ImageLoaded") and System.hasHandler("ImageFailed") then
		return
	end
	listening = true
	System.on("ImageLoaded", function(event)
		local entry = pending[event.Id]
		if entry == nil then
			return
		end
		pending[event.Id] = nil
		local image = entry.Image
		image.Width = tonumber(event.Items and event.Items[1])
		image.Height = tonumber(event.Items and event.Items[2])
		image.Loading = false
		for _, cb in entry.Callbacks do
			cb(image)
		end
		if Clover and Clover.requestFrame then
			Clover.requestFrame()
		end
	end)
	System.on("ImageFailed", function(event)
		local entry = pending[event.Id]
		if entry == nil then
			return
		end
		pending[event.Id] = nil
		local image = entry.Image
		image.Id = nil
		image.Error = event.Text or "failed to load image"
		image.Loading = false
		warn(`the image "{image.Path}" could not be loaded: {image.Error}`)
		for _, cb in entry.Callbacks do
			cb(image)
		end
		if Clover and Clover.requestFrame then
			Clover.requestFrame()
		end
	end)
end

function Images.load(path: string): Image
	local cached = loaded[path]
	if cached ~= nil then
		return cached
	end
	local ok, id, width, height = pcall(Clover.loadImage, path)
	local image: Image
	if ok then
		image = { Path = path, Id = id, Width = width, Height = height }
	else
		warn(`the image "{path}" could not be loaded: {id}`)
		image = { Path = path, Error = tostring(id) }
	end
	loaded[path] = image
	return image
end

function Images.loadAsync(path: string, callback: ((Image) -> ())?): Image
	local cached = loaded[path]
	if cached ~= nil then
		if cached.Loading and callback then
			local entry = if cached.Id then pending[cached.Id] else nil
			if entry then
				table.insert(entry.Callbacks, callback)
			end
		elseif callback then
			callback(cached)
		end
		return cached
	end
	if not (Clover and Clover.loadImageAsync) then
		local sync = Images.load(path)
		if callback then
			callback(sync)
		end
		return sync
	end
	ensureListeners()
	local id, width, height, err = Clover.loadImageAsync(path)
	local image: Image
	if err ~= nil then
		warn(`the image "{path}" could not be loaded: {err}`)
		image = { Path = path, Error = tostring(err), Loading = false }
		loaded[path] = image
		if callback then
			callback(image)
		end
		return image
	elseif width ~= nil then
		image = { Path = path, Id = id, Width = width, Height = height, Loading = false }
		loaded[path] = image
		if callback then
			callback(image)
		end
		return image
	else
		image = { Path = path, Id = id, Loading = true }
		loaded[path] = image
		pending[id] = {
			Image = image,
			Callbacks = if callback then { callback } else {},
		}
		return image
	end
end

function Images.setBudget(megabytes: number)
	if Clover and Clover.setImageBudget then
		Clover.setImageBudget(megabytes)
	end
end

function Images.unload(image: Image)
	if image.Id ~= nil then
		pending[image.Id] = nil
		if Clover and Clover.unloadImage then
			Clover.unloadImage(image.Id)
		end
	end
	loaded[image.Path] = nil
end

return Images
