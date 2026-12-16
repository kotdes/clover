# Installing Clover

Thanks for trying Clover! We are excited to see what you can build with Clover.

## Building from source
At the moment, Clover is still a pre-release software and is not published on Cargo yet. To install, please clone the GitHub repository and compile from source:

```shellscript
git clone https://github.com/kotdes/clover.git
cd clover
cargo install --path . --locked
```

This should add `clover` to your shell as an executable. If not, add Cargo’s bin folder to your PATH:

```shellscript
echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.zshrc
source ~/.zshrc
```

## Updating Clover
To update Clover, pull the latest changes from the upstream origin, and re-compile:

```shellscript
git pull
cargo install --path . --locked
```

## Uninstalling Clover
You can uninstall Clover with Cargo:

```shellscript
cargo uninstall clover
```

## Next Step
Why not create a new project with Clover’s `new` command? Read [Your New Project](./your-new-project.md) to learn more.