local State = require("../state/state")

local I18n = {}

local RTL_LANGUAGES: { [string]: boolean } = {
	ar = true,
	arc = true,
	ckb = true,
	dv = true,
	fa = true,
	ha = true,
	he = true,
	iw = true,
	khw = true,
	ks = true,
	ku = true,
	ps = true,
	sd = true,
	ug = true,
	ur = true,
	yi = true,
}

function I18n.normalize(tag: string?): string
	if type(tag) ~= "string" then
		return "en"
	end
	local trimmed = string.match(tag, "^%s*(.-)%s*$") or ""
	local base = string.match(trimmed, "^([^%.@]+)") or ""
	base = string.match(base, "^%s*(.-)%s*$") or ""
	if base == "" or string.upper(base) == "C" or string.upper(base) == "POSIX" then
		return "en"
	end
	base = string.gsub(base, "_", "-")
	local parts = {}
	for part in string.gmatch(base, "[^-]+") do
		local index = #parts + 1
		if index == 1 then
			table.insert(parts, string.lower(part))
		elseif #part == 4 and string.match(part, "^%a+$") then
			table.insert(parts, string.upper(string.sub(part, 1, 1)) .. string.lower(string.sub(part, 2)))
		elseif
			(#part == 2 and string.match(part, "^%a+$"))
			or (#part == 3 and string.match(part, "^%d+$"))
		then
			table.insert(parts, string.upper(part))
		else
			table.insert(parts, string.lower(part))
		end
	end
	if #parts == 0 then
		return "en"
	end
	return table.concat(parts, "-")
end

function I18n.language(tag: string?): string
	local norm = I18n.normalize(tag)
	return string.match(norm, "^([^-]+)") or "en"
end

function I18n.fallbackChain(tag: string?, fallback: string?): { string }
	local chain = {}
	local seen: { [string]: boolean } = {}
	local function add(value: string)
		if not seen[value] then
			seen[value] = true
			table.insert(chain, value)
		end
	end
	local norm = I18n.normalize(tag)
	local parts = {}
	for part in string.gmatch(norm, "[^-]+") do
		table.insert(parts, part)
	end
	for len = #parts, 1, -1 do
		add(table.concat(parts, "-", 1, len))
	end
	if fallback then
		local fbNorm = I18n.normalize(fallback)
		local fbParts = {}
		for part in string.gmatch(fbNorm, "[^-]+") do
			table.insert(fbParts, part)
		end
		for len = #fbParts, 1, -1 do
			add(table.concat(fbParts, "-", 1, len))
		end
	end
	return chain
end

function I18n.isRTL(tag: string?): boolean
	return RTL_LANGUAGES[I18n.language(tag)] == true
end

function I18n.direction(tag: string?): string
	return if I18n.isRTL(tag) then "RightToLeft" else "LeftToRight"
end

function I18n.pluralCategory(locale: string?, count: number): string
	local lang = I18n.language(locale)
	local n = math.abs(count)
	local i = math.floor(n)
	local hasFraction = n ~= i
	local i10 = i % 10
	local i100 = i % 100

	if
		lang == "ja"
		or lang == "zh"
		or lang == "ko"
		or lang == "vi"
		or lang == "th"
		or lang == "id"
		or lang == "ms"
		or lang == "my"
		or lang == "lo"
		or lang == "km"
		or lang == "bo"
	then
		return "other"
	elseif
		lang == "fr"
		or lang == "pt"
		or lang == "hy"
		or lang == "hi"
		or lang == "bn"
		or lang == "fa"
		or lang == "gu"
		or lang == "kn"
		or lang == "mr"
		or lang == "zu"
	then
		return if i == 0 or i == 1 then "one" else "other"
	elseif lang == "ru" or lang == "uk" or lang == "sr" or lang == "hr" or lang == "bs" or lang == "be" then
		if hasFraction then
			return "other"
		elseif i10 == 1 and i100 ~= 11 then
			return "one"
		elseif i10 >= 2 and i10 <= 4 and (i100 < 12 or i100 > 14) then
			return "few"
		else
			return "many"
		end
	elseif lang == "pl" then
		if not hasFraction and i == 1 then
			return "one"
		elseif not hasFraction and i10 >= 2 and i10 <= 4 and (i100 < 12 or i100 > 14) then
			return "few"
		elseif not hasFraction then
			return "many"
		else
			return "other"
		end
	elseif lang == "cs" or lang == "sk" then
		if not hasFraction and i == 1 then
			return "one"
		elseif not hasFraction and i >= 2 and i <= 4 then
			return "few"
		elseif hasFraction then
			return "many"
		else
			return "other"
		end
	elseif lang == "ar" then
		if n == 0 then
			return "zero"
		elseif n == 1 then
			return "one"
		elseif n == 2 then
			return "two"
		elseif not hasFraction and i100 >= 3 and i100 <= 10 then
			return "few"
		elseif not hasFraction and i100 >= 11 and i100 <= 99 then
			return "many"
		else
			return "other"
		end
	elseif lang == "he" or lang == "iw" then
		if not hasFraction and i == 1 then
			return "one"
		elseif not hasFraction and i == 2 then
			return "two"
		else
			return "other"
		end
	end

	return if n == 1 then "one" else "other"
end

local function lookupInCatalog(catalog: { [string]: any }?, key: string): any
	if catalog == nil then
		return nil
	end
	if catalog[key] ~= nil then
		return catalog[key]
	end
	local current: any = catalog
	for segment in string.gmatch(key, "[^%.]+") do
		if type(current) ~= "table" then
			return nil
		end
		current = current[segment]
		if current == nil then
			return nil
		end
	end
	return current
end

local function interpolate(template: string, params: { [string]: any }?): string
	local sentinelOpen = "\0CLOVER_LBRACE\0"
	local sentinelClose = "\0CLOVER_RBRACE\0"
	local text = string.gsub(template, "{{", sentinelOpen)
	text = string.gsub(text, "}}", sentinelClose)
	if params then
		text = string.gsub(text, "{([%w_%.%-]+)}", function(name: string)
			local value = params[name]
			if value == nil then
				return "{" .. name .. "}"
			end
			return tostring(value)
		end)
	end
	text = string.gsub(text, sentinelOpen, "{")
	text = string.gsub(text, sentinelClose, "}")
	return text
end

local function mergeTable(target: { [string]: any }, source: { [string]: any })
	for key, value in source do
		if type(value) == "table" and type(target[key]) == "table" and value.one == nil and value.other == nil then
			mergeTable(target[key], value)
		else
			target[key] = value
		end
	end
end

local NUMBER_STYLES: { [string]: { group: string, decimal: string } } = {
	en = { group = ",", decimal = "." },
	ja = { group = ",", decimal = "." },
	zh = { group = ",", decimal = "." },
	ko = { group = ",", decimal = "." },
	th = { group = ",", decimal = "." },
	he = { group = ",", decimal = "." },
	ar = { group = ",", decimal = "." },
	de = { group = ".", decimal = "," },
	es = { group = ".", decimal = "," },
	it = { group = ".", decimal = "," },
	pt = { group = ".", decimal = "," },
	nl = { group = ".", decimal = "," },
	tr = { group = ".", decimal = "," },
	da = { group = ".", decimal = "," },
	el = { group = ".", decimal = "," },
	vi = { group = ".", decimal = "," },
	id = { group = ".", decimal = "," },
	fr = { group = " ", decimal = "," },
	ru = { group = " ", decimal = "," },
	pl = { group = " ", decimal = "," },
	cs = { group = " ", decimal = "," },
	sk = { group = " ", decimal = "," },
	sv = { group = " ", decimal = "," },
	fi = { group = " ", decimal = "," },
	uk = { group = " ", decimal = "," },
	no = { group = " ", decimal = "," },
	nb = { group = " ", decimal = "," },
	nn = { group = " ", decimal = "," },
}

local function numberStyle(locale: string?): { group: string, decimal: string }
	local norm = I18n.normalize(locale)
	if norm == "de-CH" or norm == "fr-CH" or norm == "it-CH" then
		return { group = "'", decimal = "." }
	end
	return NUMBER_STYLES[I18n.language(norm)] or NUMBER_STYLES.en
end

function I18n.formatNumber(
	value: number,
	options: { Decimals: number?, MinDecimals: number?, MaxDecimals: number?, Grouping: boolean?, Locale: string? }?,
	locale: string?
): string
	local loc = (options and options.Locale) or locale or "en-US"
	local style = numberStyle(loc)
	local grouping = if options and options.Grouping == false then false else true
	local minDec = if options and options.Decimals ~= nil
		then options.Decimals
		elseif options and options.MinDecimals ~= nil then options.MinDecimals
		else 0
	local maxDec = if options and options.Decimals ~= nil
		then options.Decimals
		elseif options and options.MaxDecimals ~= nil then options.MaxDecimals
		else 3

	local negative = value < 0
	local abs = math.abs(value)
	local factor = 10 ^ maxDec
	local rounded = math.floor(abs * factor + 0.5) / factor
	local formatted = string.format(`%.{maxDec}f`, rounded)
	local intPart, fracPart = string.match(formatted, "^(%d+)%.?(%d*)$")
	intPart = intPart or "0"
	fracPart = fracPart or ""

	if #fracPart > minDec then
		while #fracPart > minDec and string.sub(fracPart, -1) == "0" do
			fracPart = string.sub(fracPart, 1, -2)
		end
	end
	while #fracPart < minDec do
		fracPart ..= "0"
	end

	if grouping and #intPart > 3 then
		local out = {}
		local len = #intPart
		for i = 1, len do
			table.insert(out, string.sub(intPart, i, i))
			local remaining = len - i
			if remaining > 0 and remaining % 3 == 0 then
				table.insert(out, style.group)
			end
		end
		intPart = table.concat(out)
	end

	local result = if #fracPart > 0 then intPart .. style.decimal .. fracPart else intPart
	return if negative and rounded > 0 then "-" .. result else result
end

function I18n.formatPercent(value: number, options: any?, locale: string?): string
	local loc = (options and options.Locale) or locale or "en-US"
	local lang = I18n.language(loc)
	local num = I18n.formatNumber(value * 100, options, loc)
	if lang == "fr" or lang == "de" or lang == "ru" or lang == "pl" or lang == "fi" or lang == "sv" then
		return num .. " %"
	end
	return num .. "%"
end

local CURRENCY_SYMBOLS: { [string]: string } = {
	USD = "$",
	EUR = "€",
	GBP = "£",
	JPY = "¥",
	CNY = "¥",
	KRW = "₩",
	CAD = "CA$",
	AUD = "A$",
	INR = "₹",
	BRL = "R$",
	CHF = "CHF",
	RUB = "₽",
	SAR = "ر.س",
	AED = "د.إ",
}

local ZERO_DECIMAL_CURRENCIES: { [string]: boolean } = {
	JPY = true,
	KRW = true,
	VND = true,
}

function I18n.formatCurrency(value: number, currency: string, options: any?, locale: string?): string
	local loc = (options and options.Locale) or locale or "en-US"
	local lang = I18n.language(loc)
	local code = string.upper(currency)
	local symbol = CURRENCY_SYMBOLS[code] or code
	local opts = if options then table.clone(options) else {}
	if opts.Decimals == nil and opts.MinDecimals == nil and opts.MaxDecimals == nil then
		opts.Decimals = if ZERO_DECIMAL_CURRENCIES[code] then 0 else 2
	end
	local negative = value < 0
	local num = I18n.formatNumber(math.abs(value), opts, loc)
	local suffix = lang == "fr"
		or lang == "de"
		or lang == "es"
		or lang == "it"
		or lang == "ru"
		or lang == "pl"
		or lang == "sv"
		or lang == "fi"
		or lang == "cs"
	local body = if suffix then num .. " " .. symbol else symbol .. num
	return if negative then "-" .. body else body
end

local MONTHS_SHORT: { [string]: { string } } = {
	en = { "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec" },
	fr = { "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc." },
	de = { "Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez" },
	es = { "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic" },
	ru = { "янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек." },
	ar = { "يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر" },
}

local MONTHS_LONG: { [string]: { string } } = {
	en = {
		"January", "February", "March", "April", "May", "June",
		"July", "August", "September", "October", "November", "December",
	},
	fr = {
		"janvier", "février", "mars", "avril", "mai", "juin",
		"juillet", "août", "septembre", "octobre", "novembre", "décembre",
	},
	de = {
		"Januar", "Februar", "März", "April", "Mai", "Juni",
		"Juli", "August", "September", "Oktober", "November", "Dezember",
	},
	es = {
		"enero", "febrero", "marzo", "abril", "mayo", "junio",
		"julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre",
	},
	ru = {
		"января", "февраля", "марта", "апреля", "мая", "июня",
		"июля", "августа", "сентября", "октября", "ноября", "декабря",
	},
	ar = MONTHS_SHORT.ar,
}

function I18n.formatDate(
	input: number | { year: number, month: number, day: number, hour: number?, min: number?, sec: number? },
	style: string?,
	locale: string?,
	options: { Local: boolean? }?
): string
	local loc = locale or "en-US"
	local norm = I18n.normalize(loc)
	local lang = I18n.language(norm)
	local d: any = if type(input) == "number"
		then os.date(if options and options.Local then "*t" else "!*t", input)
		else input
	local year = d.year or 1970
	local month = math.clamp(d.month or 1, 1, 12)
	local day = d.day or 1
	local hour = d.hour or 0
	local min = d.min or 0

	local kind = style or "Medium"
	if kind == "Time" then
		return string.format("%02d:%02d", hour, min)
	end

	local dateText: string
	if kind == "Short" then
		if norm == "en-US" then
			dateText = string.format("%d/%d/%04d", month, day, year)
		elseif lang == "ja" or lang == "zh" or lang == "ko" then
			dateText = string.format("%04d/%02d/%02d", year, month, day)
		elseif lang == "de" or lang == "ru" or lang == "pl" or lang == "cs" then
			dateText = string.format("%02d.%02d.%04d", day, month, year)
		else
			dateText = string.format("%02d/%02d/%04d", day, month, year)
		end
	elseif lang == "ja" or lang == "zh" then
		dateText = `{year}年{month}月{day}日`
	elseif lang == "ko" then
		dateText = `{year}년 {month}월 {day}일`
	else
		local tableMonths = if kind == "Long"
			then (MONTHS_LONG[lang] or MONTHS_LONG.en)
			else (MONTHS_SHORT[lang] or MONTHS_SHORT.en)
		local monthName = tableMonths[month]
		if norm == "en-US" then
			dateText = `{monthName} {day}, {year}`
		elseif lang == "de" then
			dateText = `{day}. {monthName} {year}`
		elseif lang == "es" then
			dateText = `{day} de {monthName} de {year}`
		else
			dateText = `{day} {monthName} {year}`
		end
	end

	if kind == "DateTime" then
		return `{dateText} {string.format("%02d:%02d", hour, min)}`
	end
	return dateText
end

local RELATIVE_WORDS: { [string]: any } = {
	en = {
		now = "just now",
		past = "{n} {u} ago",
		future = "in {n} {u}",
		units = {
			second = { one = "second", other = "seconds" },
			minute = { one = "minute", other = "minutes" },
			hour = { one = "hour", other = "hours" },
			day = { one = "day", other = "days" },
			month = { one = "month", other = "months" },
			year = { one = "year", other = "years" },
		},
	},
	fr = {
		now = "à l'instant",
		past = "il y a {n} {u}",
		future = "dans {n} {u}",
		units = {
			second = { one = "seconde", other = "secondes" },
			minute = { one = "minute", other = "minutes" },
			hour = { one = "heure", other = "heures" },
			day = { one = "jour", other = "jours" },
			month = { one = "mois", other = "mois" },
			year = { one = "an", other = "ans" },
		},
	},
	de = {
		now = "gerade eben",
		past = "vor {n} {u}",
		future = "in {n} {u}",
		units = {
			second = { one = "Sekunde", other = "Sekunden" },
			minute = { one = "Minute", other = "Minuten" },
			hour = { one = "Stunde", other = "Stunden" },
			day = { one = "Tag", other = "Tagen" },
			month = { one = "Monat", other = "Monaten" },
			year = { one = "Jahr", other = "Jahren" },
		},
	},
	es = {
		now = "ahora mismo",
		past = "hace {n} {u}",
		future = "en {n} {u}",
		units = {
			second = { one = "segundo", other = "segundos" },
			minute = { one = "minuto", other = "minutos" },
			hour = { one = "hora", other = "horas" },
			day = { one = "día", other = "días" },
			month = { one = "mes", other = "meses" },
			year = { one = "año", other = "años" },
		},
	},
	ja = {
		now = "たった今",
		past = "{n}{u}前",
		future = "{n}{u}後",
		units = {
			second = { other = "秒" },
			minute = { other = "分" },
			hour = { other = "時間" },
			day = { other = "日" },
			month = { other = "か月" },
			year = { other = "年" },
		},
	},
	zh = {
		now = "刚刚",
		past = "{n}{u}前",
		future = "{n}{u}后",
		units = {
			second = { other = "秒" },
			minute = { other = "分钟" },
			hour = { other = "小时" },
			day = { other = "天" },
			month = { other = "个月" },
			year = { other = "年" },
		},
	},
	ru = {
		now = "только что",
		past = "{n} {u} назад",
		future = "через {n} {u}",
		units = {
			second = { one = "секунду", few = "секунды", many = "секунд", other = "секунд" },
			minute = { one = "минуту", few = "минуты", many = "минут", other = "минут" },
			hour = { one = "час", few = "часа", many = "часов", other = "часов" },
			day = { one = "день", few = "дня", many = "дней", other = "дней" },
			month = { one = "месяц", few = "месяца", many = "месяцев", other = "месяцев" },
			year = { one = "год", few = "года", many = "лет", other = "лет" },
		},
	},
	ar = {
		now = "الآن",
		past = "منذ {n} {u}",
		future = "خلال {n} {u}",
		units = {
			second = { zero = "ثانية", one = "ثانية", two = "ثانيتين", few = "ثوانٍ", many = "ثانية", other = "ثانية" },
			minute = { zero = "دقيقة", one = "دقيقة", two = "دقيقتين", few = "دقائق", many = "دقيقة", other = "دقيقة" },
			hour = { zero = "ساعة", one = "ساعة", two = "ساعتين", few = "ساعات", many = "ساعة", other = "ساعة" },
			day = { zero = "يوم", one = "يوم", two = "يومين", few = "أيام", many = "يوماً", other = "يوم" },
			month = { zero = "شهر", one = "شهر", two = "شهرين", few = "أشهر", many = "شهراً", other = "شهر" },
			year = { zero = "سنة", one = "سنة", two = "سنتين", few = "سنوات", many = "سنة", other = "سنة" },
		},
	},
}

function I18n.formatRelativeTime(seconds: number, locale: string?): string
	local loc = locale or "en-US"
	local lang = I18n.language(loc)
	local dict = RELATIVE_WORDS[lang] or RELATIVE_WORDS.en
	local abs = math.abs(seconds)
	if abs < 5 then
		return dict.now
	end
	local unitName: string
	local count: number
	if abs < 60 then
		unitName, count = "second", math.floor(abs + 0.5)
	elseif abs < 3600 then
		unitName, count = "minute", math.floor(abs / 60 + 0.5)
	elseif abs < 86400 then
		unitName, count = "hour", math.floor(abs / 3600 + 0.5)
	elseif abs < 2592000 then
		unitName, count = "day", math.floor(abs / 86400 + 0.5)
	elseif abs < 31536000 then
		unitName, count = "month", math.floor(abs / 2592000 + 0.5)
	else
		unitName, count = "year", math.floor(abs / 31536000 + 0.5)
	end
	local forms = dict.units[unitName]
	local cat = I18n.pluralCategory(loc, count)
	local unitLabel = forms[cat] or forms.other
	local template = if seconds < 0 then dict.past else dict.future
	return interpolate(template, { n = count, u = unitLabel })
end

local LIST_CONNECTORS: { [string]: { Conjunction: string, Disjunction: string, sep: string } } = {
	en = { Conjunction = "and", Disjunction = "or", sep = ", " },
	fr = { Conjunction = "et", Disjunction = "ou", sep = ", " },
	de = { Conjunction = "und", Disjunction = "oder", sep = ", " },
	es = { Conjunction = "y", Disjunction = "o", sep = ", " },
	ru = { Conjunction = "и", Disjunction = "или", sep = ", " },
	ar = { Conjunction = "و", Disjunction = "أو", sep = "، " },
	ja = { Conjunction = "、", Disjunction = "または", sep = "、" },
	zh = { Conjunction = "和", Disjunction = "或", sep = "、" },
}

function I18n.formatList(items: { string }, style: string?, locale: string?): string
	local n = #items
	if n == 0 then
		return ""
	elseif n == 1 then
		return items[1]
	end
	local kind = style or "Conjunction"
	if kind == "Narrow" then
		return table.concat(items, ", ")
	end
	local lang = I18n.language(locale)
	local cfg = LIST_CONNECTORS[lang] or LIST_CONNECTORS.en
	local conj = if kind == "Disjunction" then cfg.Disjunction else cfg.Conjunction
	if lang == "ja" and kind == "Conjunction" then
		return table.concat(items, "、")
	end
	if n == 2 then
		return `{items[1]} {conj} {items[2]}`
	end
	local head = table.concat(items, cfg.sep, 1, n - 1)
	return `{head}{cfg.sep}{conj} {items[n]}`
end

function I18n.new(
	scope: any,
	options: { Locale: string?, Fallback: string?, Catalogs: { [string]: any }? }?
)
	local initialLocale = I18n.normalize(
		(options and options.Locale)
			or (Clover and Clover.system and Clover.system.Locale)
			or "en-US"
	)
	local fallbackLocale = I18n.normalize((options and options.Fallback) or "en")
	local catalogs: { [string]: { [string]: any } } = {}
	if options and options.Catalogs then
		for tag, catalog in options.Catalogs do
			local norm = I18n.normalize(tag)
			catalogs[norm] = catalogs[norm] or {}
			mergeTable(catalogs[norm], catalog)
		end
	end

	local locale = scope:Value(initialLocale)
	local version = scope:Value(0)
	local direction = scope:Computed(function(use)
		return I18n.direction(use(locale))
	end)
	local isRTL = scope:Computed(function(use)
		return I18n.isRTL(use(locale))
	end)

	local instance: any = {
		locale = locale,
		direction = direction,
		isRTL = isRTL,
	}

	function instance.register(_self: any, tag: string, catalog: { [string]: any })
		local norm = I18n.normalize(tag)
		catalogs[norm] = catalogs[norm] or {}
		mergeTable(catalogs[norm], catalog)
		version:set(State.peek(version) + 1)
	end

	function instance.setLocale(_self: any, tag: string)
		locale:set(I18n.normalize(tag))
	end

	function instance.getLocale(_self: any): string
		return State.peek(locale)
	end

	local function resolveEntry(key: string, targetLocale: string): (any, string)
		local chain = I18n.fallbackChain(targetLocale, fallbackLocale)
		for _, tag in chain do
			local entry = lookupInCatalog(catalogs[tag], key)
			if entry ~= nil then
				return entry, tag
			end
		end
		return nil, targetLocale
	end

	function instance.has(_self: any, key: string, overrideLocale: string?): boolean
		local target = overrideLocale or State.peek(locale)
		local entry = resolveEntry(key, target)
		return entry ~= nil
	end

	function instance.t(_self: any, key: string, params: { [string]: any }?, overrideLocale: string?): string
		local target = overrideLocale or State.peek(locale)
		local entry, resolvedLocale = resolveEntry(key, target)
		if entry == nil then
			if params and params.default ~= nil then
				return interpolate(tostring(params.default), params)
			end
			return key
		end
		local template: string
		if type(entry) == "table" then
			local count = if params and type(params.count) == "number" then params.count else 0
			local exact = entry["=" .. tostring(count)] or entry[tostring(count)]
			if type(exact) == "string" then
				template = exact
			else
				local cat = I18n.pluralCategory(resolvedLocale, count)
				template = entry[cat] or entry.other or key
			end
		else
			template = tostring(entry)
		end
		return interpolate(template, params)
	end

	function instance.text(_self: any, innerScope: any, key: string, params: { [string]: any }?)
		return innerScope:Computed(function(use)
			local currentLocale = use(locale)
			use(version)
			local resolvedParams: { [string]: any }? = nil
			if params then
				resolvedParams = {}
				for k, v in params do
					(resolvedParams :: { [string]: any })[k] = use(v)
				end
			end
			return instance:t(key, resolvedParams, currentLocale)
		end)
	end

	function instance.formatNumber(_self: any, value: number, opts: any?): string
		return I18n.formatNumber(value, opts, State.peek(locale))
	end

	function instance.formatPercent(_self: any, value: number, opts: any?): string
		return I18n.formatPercent(value, opts, State.peek(locale))
	end

	function instance.formatCurrency(_self: any, value: number, currency: string, opts: any?): string
		return I18n.formatCurrency(value, currency, opts, State.peek(locale))
	end

	function instance.formatDate(_self: any, input: any, style: string?, opts: any?): string
		return I18n.formatDate(input, style, State.peek(locale), opts)
	end

	function instance.formatRelativeTime(_self: any, seconds: number): string
		return I18n.formatRelativeTime(seconds, State.peek(locale))
	end

	function instance.formatList(_self: any, items: { string }, style: string?): string
		return I18n.formatList(items, style, State.peek(locale))
	end

	return instance
end

local defaultScope: any = nil
local defaultInstance: any = nil

function I18n.default()
	if defaultInstance == nil then
		defaultScope = State.scoped(State)
		defaultInstance = I18n.new(defaultScope)
	end
	return defaultInstance
end

function I18n.reset()
	if defaultScope ~= nil then
		State.doCleanup(defaultScope)
		defaultScope = nil
		defaultInstance = nil
	end
end

function I18n.register(tag: string, catalog: { [string]: any })
	I18n.default():register(tag, catalog)
end

function I18n.setLocale(tag: string)
	I18n.default():setLocale(tag)
end

function I18n.getLocale(): string
	return I18n.default():getLocale()
end

function I18n.t(key: string, params: { [string]: any }?, overrideLocale: string?): string
	return I18n.default():t(key, params, overrideLocale)
end

return I18n
