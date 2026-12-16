# Rust Extensions
In this section, we will call a Rust function from Luau.

Let’s be honest first: **you may never need this**. Drawing, text, images, storage, dialogs and menus are already part of Clover, and you can write a whole app without a line of Rust. Reach for an extension when you need something Clover does not offer, such as playing audio, using a Rust library or doing heavy calculations.

You will need [Rust](https://rustup.rs) installed. You do not need to be an expert in it for this page.

## Creating the Project
This time, say **Yes** when `clover new` asks about a Rust extension:

```shellscript
clover new native-demo
cd native-demo
```

You will find two new files:

```
native-demo/
├── Cargo.toml    # your app is now a Rust program
├── src/
│   └── main.rs   # your extension lives here
└── main.luau     # your interface, as before
```

The big change is this: instead of running your script with `clover`, you now build **your own** version of Clover, one that knows a few extra tricks.

## Reading the Extension
Open `src/main.rs`:

```rust
use clover::script::{Context, Extension};

/// Native code for this app. Luau calls it as `Clover.native`.
struct Native;

impl Extension for Native {
    fn register(&self, context: &Context) -> mlua::Result<()> {
        let table = context.lua.create_table()?;
        table.set(
            "add",
            context
                .lua
                .create_function(|_, (a, b): (f64, f64)| Ok(a + b))?,
        )?;
        context.clover.set("native", table)
    }
}

fn main() -> std::process::ExitCode {
    clover::run(vec![Box::new(Native)])
}
```

It looks like a lot, but it is only doing three things:

1. `create_table` makes an empty Luau table.
2. `table.set("add", ...)` puts a function called `add` in it. The part that matters is `|_, (a, b): (f64, f64)| Ok(a + b)`: it takes two numbers and gives back their sum.
3. `context.clover.set("native", table)` hangs that table on `Clover`, under the name `native`.

And `main` starts Clover with your extension included.

## Calling It From Luau
Add this line near the top of `main.luau`:

```luau
print(Clover.native.add(2, 3))
```

Then run your app:

```shellscript
cargo run -- main.luau --watch
```

The first build takes a while, as Cargo is compiling Clover too. Go and make yourself a drink. Once the window opens, you should see `5` in your terminal. You just called Rust from Luau!

## Adding Your Own
Let’s add one more, right below `add`:

```rust
table.set(
    "shout",
    context
        .lua
        .create_function(|_, text: String| Ok(text.to_uppercase()))?,
)?;
```

Then call it:

```luau
print(Clover.native.shout("hello"))
```

Stop your app with `Ctrl+C` and run it again. Unlike your Luau, Rust code has to be compiled, so `--watch` will not pick up changes to it.

## Good to Know
- **Keep functions quick.** Your interface waits while a function runs, so anything slow will freeze the window. Do slow work on another thread.
- **Luau first.** Let Rust do the one thing Luau cannot, and keep the rest of your app in Luau, where you can change it without waiting for a build.
- **Extensions need a window.** Snapshots (`--snapshot`) and `--run` do not load them. If your script has to work there too, check first with `if Clover.native then`.

## Where to Go From Here
That is the end of the essentials. You can lay out an app, style it, keep it up to date, animate it, split it into components and reach into Rust when you need to.

The best next step is to build something you actually want to use. It does not have to be big. Have fun!
