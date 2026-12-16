# Your New Project
In this section, we will create a project using Clover’s `new` interactive constructor command.

## Creating a Project

Once you have installed Clover, you should be able to run this command in your shell:

```shellscript
clover new
```

This should spawn an interactive prompt walking you through the setup process of a Clover project:

```shellscript
┌  clover new
│
◆  Where should the project go?
│  ____
└  
```

Enter your project name, and Clover will create a folder with that name under your current working directory. Next, it asks which template you would like to start with:

```shellscript
┌  clover new
│
◇  Where should the project go?
│  demo
│
◆  Which template?
│  ● Counter (a button that counts clicks)
│  ○ Blank 
└  
```

This time, we will choose the blank template. Clover then asks whether to set up VS Code support for Luau:

```shellscript
┌  clover new
│
◇  Where should the project go?
│  demo
│
◇  Which template?
│  Blank 
│
◆  Set up VS Code for Luau?
│  ● Yes  / ○ No 
└  
```

If you are using VS Code, it is recommended to choose `Yes`. Clover will automatically insert the recommended configurations for the [Luau Language Server](https://marketplace.visualstudio.com/items?itemName=JohnnyMorganz.luau-lsp) extension to `.vscode/settings.json`, which should look like this:

```json
{
        "luau-lsp.platform.type": "standard",
        "luau-lsp.ignoreGlobs": [".clover/**"],
        "luau-lsp.types.definitionFiles": {
                "@clover": ".clover/types/clover.d.luau"
        }
}
```

If you do not have the aforementioned extension, you need to install it yourself. It is not required but recommended for an optimal developer experience.

```shellscript
┌  clover new
│
◇  Where should the project go?
│  demo
│
◇  Which template?
│  Blank 
│
◇  Set up VS Code for Luau?
│  Yes 
│
◆  Add a Rust extension?
│  ○ Yes  / ● No 
└  
```

Clover should now ask if your project requires a Rust extension or not. For now, choose `No`.

If you use Git and would like to have your changes tracked for this project, choose `Yes` for `Start a git repository?` or initialise it yourself later.

At the end, you should expect a response from Clover similar to this:

```shellscript
┌  clover new
│
◇  Where should the project go?
│  demo
│
◇  Which template?
│  Blank 
│
◇  Set up VS Code for Luau?
│  Yes 
│
◇  Add a Rust extension?
│  No 
│
◇  Start a git repository?
│  Yes 
│
└  cd demo && clover main.luau --watch
After cloning it or updating Clover, run `clover prepare` for the editor.
```

## Running Your Project

If you run `clover main.luau --watch` after changing directory to the project folder, you should expect to see a new window spawning with a blue sheet:

![A window of the demo project using `clover main.luau --watch`](./assets/demo-project-result.png)

> The `--watch` flag in Clover informs the runtime to watch for any local changes made and reloads the window to apply the new changes, this is also known as Hot Reloading.

## Understanding `main.luau`

Now, let’s look into what `main.luau` does:

```luau
local elapsed = 0

local function frame(dt: number): { number }
	elapsed += dt
	local pulse = 0.5 + 0.5 * math.sin(elapsed)
	return { 0.12, 0.2 + 0.2 * pulse, 0.3 + 0.3 * pulse, 1 }
end

return {
	frame = frame,
}
```

First thing you will notice is a `frame` function producing a table of numbers that may seem ambiguous and unfamiliar, but it is actually returning an RGBA colour table: `Red`, `Green`, `Blue` and `Alpha` with the `Green` and `Blue` value pulsing and other values fixed.

Although we called Clover “Fusion but Desktop”, this syntax may seem unfamiliar compared to how you create interfaces with Fusion. To explain, what you are seeing here is the lowest level Clover can get, which is the contract between your script and the host (also known as the Rust side of Clover, which opens the window and draws to it).

This script returns a table, and the host looks in it for a key named `frame`. It calls that function to ask, "what should I show now?", passing `dt`, the number of seconds since the previous frame. When the answer is a table of four numbers from 0 to 1, the host fills the whole window with that colour.

> Note that the `frame` function has nothing to do with the `Frame` element. Here, "frame" means a single picture, as in "frames per second". This can get somewhat confusing and we hope to correct this eventually in the future.

## Building with `App.mount`

You will rarely write `frame` yourself. To build an interface the way you would with Fusion, use `App.mount`, which creates the `frame` function for you. Let’s load in some libraries to help us build interfaces faster:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
```

The `App` library provides the function that mounts interfaces into a window, which is the entry point for every windowed app:

```luau
return App.mount(function(scope, app)
	return Elements.Frame {}
end)
```

The function you give `App.mount` must return an element, so we return an empty `Frame` for now.

If you are familiar with `Fusion`, the returned `scope` argument is essentially the same concept, allowing you to destroy everything created for a UI or feature in one shot, such as an array of elements, functions, nested scopes, states and more.

The `app` table describes the window and the system the user is using. `app.window` (`Width`, `Height`, `Scale`), `app.system` (`Theme`, `AccentColor`, `ReducedMotion`, `HighContrast`, `ReducedTransparency`, `DifferentiateWithoutColor`, `InvertColors`, `Locale`, `Languages`, `Platform`) and `app.insets` are state objects, which we explain under Reactivity below. It also has functions such as `app.every(s, fn)`, `app.after(s, fn)`, `app.focus`, `app.blur` and `app.announce`.

Since `App.mount` now creates the `frame` function for us, delete `elapsed` and `frame` from `main.luau`. Your code should look like this:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")

return App.mount(function(scope, app)
	return Elements.Frame {}
end)
```

### Elements

Again, if you come from a Roblox development background and have used Fusion before, you should find writing UI in Clover somewhat similar, except there are far fewer elements than in Roblox:

- `Elements.Frame` --- a container;
- `Elements.Glyph` --- an image object for displaying vector images such as `SVG` formats;
- `Elements.ImageLabel` --- an image object; and
- `Elements.Text` --- a text object.

`ScrollArea` and `TextBox` are also available, under `@clover/components`.

In this example, we will use `Elements.Frame`. Each element is a function that takes a table of properties and returns an element:

```luau
Elements.Frame {
    BackgroundColor3 = ...
}
```

Let’s give ours a size:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")

return App.mount(function(scope, app)
	return Elements.Frame {
		Size = { "fill", "fill" },
	}
end)
```

### Sizing

Clover uses a simpler model than Roblox for sizing elements, but it should be versatile enough for the majority of cases. `Size = { width, height }` accepts four kinds of values for each axis:

| Value    | Meaning                                                                         |
|----------|---------------------------------------------------------------------------------|
| `120`    | Exact size in logical points                                                    |
| `"50%"`  | Percentage of the parent's inner size                                           |
| `"auto"` | Shrink-wrap to fit contents                                                     |
| `"fill"` | Stretch to fill remaining space on the main axis, or `"100%"` on the cross axis |

You can also constrain sizes with `MinSize = { w, h }`, `MaxSize = { w, h }`, and `AspectRatio = width / height`.

`Padding` and `Margin` accept a single number (`16` for all sides), a `{ vertical, horizontal }` pair (`{ 10, 16 }`), or four sides `{ top, right, bottom, left }`.

### Colour

Now, the final bit, the background colour. We consolidated all colour-related features in a `Color3` (`@clover/draw/color3`) library, similar to Roblox’s to an extent, with constructors such as:

| Constructor                         | Range                                   |
|-------------------------------------|-----------------------------------------|
| `Color3.fromHex("#2f6fed")`         | `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA` |
| `Color3.fromRGB(47, 111, 237)`      | `0..255`                                |
| `Color3.new(r, g, b, a?)`           | `0..1`                                  |
| `Color3.fromHSL(h, s, l, a?)`       | `0..360`, `0..100`, `0..100`            |
| `Color3.fromOklab(l, a, b, alpha?)` | `0..1` lightness                        |
| `Color3.fromOklch(l, c, h, alpha?)` | Perceptual lightness, chroma, hue (`°`) |

> One important note is that `Color3` is immutable: you cannot modify an existing `Color3` value, but you can derive from it using modifier and blending functions:

```luau
local Color3 = require("@clover/draw/color3")

local primary = Color3.fromHex("#2f6fed")
local hover = primary:Lighten(0.07)
local pressed = primary:Lighten(0.12)
local soft = primary:Mix(Color3.fromHex("#ffffff"), 0.85) -- (1)
```

1. `:Mix` interpolates in Oklab, keeping perceived brightness even across hues.

Most Element properties take inspiration from Roblox, so in this case, we can apply background colour to a `Frame` using `BackgroundColor3`:

```luau
...
return App.mount(function(scope, app)
	return Elements.Frame {
		Size = { "fill", "fill" },
		BackgroundColor3 = Color3.fromRGB(47, 111, 237),
	}
end)
```

![A window with a blue `Frame` created using `Elements.Frame`](./assets/demo-project-rewrite-frame-result.png)

We are so close. We just need to make the colour pulse like the initial template did, which brings us to reactivity.

## Reactivity

So far, our `Frame` is given a colour once, and it stays that colour. To change it, you might expect to assign a new colour to the `Frame` later. In Clover, as in Fusion, you instead give the property a value that can change, and Clover updates the element whenever it does.

These values are called state objects, and you create them from `scope`:

- `scope:Value(initial)` holds a value that you can change with `:set()`.
- `scope:Computed(function(use) ... end)` works out a value from other state objects. Read them with `use`, and the result is recalculated when any of them changes.

```luau
local elapsed = scope:Value(0)

local doubled = scope:Computed(function(use)
	return use(elapsed) * 2
end)

elapsed:set(5) -- doubled is now 10
```

To read a state object outside of a `Computed`, use `State.peek` from `@clover/state/state`.

### Changing a value every frame

The blank template added `dt` to `elapsed` on every frame. We can do the same with `Frames.whileActive`, which calls your function every frame for as long as it returns `true`:

```luau
local elapsed = scope:Value(0)

table.insert(scope, Frames.whileActive(function(dt)
	elapsed:set(State.peek(elapsed) + dt)
	return true
end))
```

`Frames.whileActive` returns a function that stops it. Adding that function to `scope` means it stops when the rest of the scope is destroyed.

### Putting it together

Next, we turn `elapsed` into a colour with a `Computed`, using the same calculation as before, and give it to `BackgroundColor3`:

```luau
local App = require("@clover/ui/app")
local Color3 = require("@clover/draw/color3")
local Elements = require("@clover/ui/elements")
local Frames = require("@clover/ui/frames")
local State = require("@clover/state/state")

return App.mount(function(scope, app)
	local elapsed = scope:Value(0)

	table.insert(scope, Frames.whileActive(function(dt)
		elapsed:set(State.peek(elapsed) + dt)
		return true
	end))

	local colour = scope:Computed(function(use)
		local pulse = 0.5 + 0.5 * math.sin(use(elapsed))
		return Color3.new(0.12, 0.2 + 0.2 * pulse, 0.3 + 0.3 * pulse)
	end)

	return Elements.Frame {
		Size = { "fill", "fill" },
		BackgroundColor3 = colour,
	}
end)
```

Save the file, and the window should pulse just like the blank template did.

Notice that we never touch the `Frame` after creating it. We only change `elapsed`: `colour` is recalculated from it, and the `Frame` follows `colour`.

## Next Step
Now that you know your way around a project, let’s build something you can click: [Building a Counter](./building-a-counter.md).
