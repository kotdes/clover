use std::{
    fs, io,
    io::IsTerminal,
    path::{Path, PathBuf},
    process::Command,
};

use crate::script::library;

const USAGE: &str = "usage: clover new [directory] [--template counter|blank] [--[no-]vscode] [--[no-]extension] [--[no-]git] [--yes]";

const COUNTER: &str = include_str!("../templates/counter.luau");
const BLANK: &str = include_str!("../templates/blank.luau");
const EXTENSION_MAIN: &str = include_str!("../templates/main.rs.template");
const TYPES: &str = include_str!("../../types/clover.d.luau");

const LUAURC: &str = "{\n\t\"aliases\": {\n\t\t\"clover\": \".clover/luau\"\n\t}\n}\n";
const VSCODE: &str = "{\n\t\"luau-lsp.platform.type\": \"standard\",\n\t\"luau-lsp.ignoreGlobs\": [\".clover/**\"],\n\t\"luau-lsp.types.definitionFiles\": {\n\t\t\"@clover\": \".clover/types/clover.d.luau\"\n\t}\n}\n";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Template {
    #[default]
    Counter,
    Blank,
}

#[derive(Debug, Default)]
struct Options {
    directory: Option<String>,
    template: Option<Template>,
    vscode: Option<bool>,
    extension: Option<bool>,
    git: Option<bool>,
    yes: bool,
}

struct Project {
    directory: PathBuf,
    template: Template,
    vscode: bool,
    extension: bool,
    git: bool,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--template" => {
                options.template = Some(match args.next().map(String::as_str) {
                    Some("counter") => Template::Counter,
                    Some("blank") => Template::Blank,
                    _ => return Err("--template needs counter or blank".into()),
                });
            }
            "--vscode" => options.vscode = Some(true),
            "--no-vscode" => options.vscode = Some(false),
            "--extension" => options.extension = Some(true),
            "--no-extension" => options.extension = Some(false),
            "--git" => options.git = Some(true),
            "--no-git" => options.git = Some(false),
            "--yes" | "-y" => options.yes = true,
            other if other.starts_with('-') => return Err(USAGE.into()),
            _ if options.directory.is_none() => options.directory = Some(arg.clone()),
            _ => return Err(USAGE.into()),
        }
    }
    Ok(options)
}

fn check_directory(directory: &str) -> Result<(), String> {
    if directory.trim().is_empty() {
        return Err("enter a folder name".into());
    }
    let path = Path::new(directory);
    match fs::read_dir(path) {
        Ok(mut entries) => match entries.next() {
            Some(_) => Err(format!("{directory} is not empty")),
            None => Ok(()),
        },
        Err(_) if path.exists() => Err(format!("{directory} is not a folder")),
        Err(_) => Ok(()),
    }
}

fn ask(options: Options) -> io::Result<Project> {
    cliclack::intro("clover new")?;
    let directory = match options.directory {
        Some(directory) => directory,
        None => cliclack::input("Where should the project go?")
            .placeholder("my-app")
            .default_input("my-app")
            .validate(|input: &String| check_directory(input))
            .interact()?,
    };
    let template = match options.template {
        Some(template) => template,
        None => cliclack::select("Which template?")
            .item(Template::Counter, "Counter", "a button that counts clicks")
            .item(Template::Blank, "Blank", "a window with a changing colour")
            .interact()?,
    };
    let confirm = |answer: Option<bool>, question: &str, initial: bool| match answer {
        Some(answer) => Ok(answer),
        None => cliclack::confirm(question)
            .initial_value(initial)
            .interact(),
    };
    Ok(Project {
        directory: directory.into(),
        template,
        vscode: confirm(options.vscode, "Set up VS Code for Luau?", true)?,
        extension: confirm(options.extension, "Add a Rust extension?", false)?,
        git: confirm(options.git, "Start a git repository?", true)?,
    })
}

fn package_name(directory: &Path) -> String {
    let folder = directory
        .canonicalize()
        .ok()
        .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let name: String = folder
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '_' => c.to_ascii_lowercase(),
            _ => '-',
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name
    } else {
        format!("app-{name}")
    }
}

fn write(path: &Path, contents: &str) -> Result<(), String> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent)
        .and_then(|()| fs::write(path, contents))
        .map_err(|err| format!("cannot write {}: {err}", path.display()))
}

pub fn prepare(root: &Path) -> Result<(), String> {
    library::write_to(&root.join(".clover/luau"))
        .map_err(|err| format!("cannot write the Luau modules: {err}"))?;
    write(&root.join(".clover/types/clover.d.luau"), TYPES)
}

fn generate(project: &Project) -> Result<(), String> {
    let root = &project.directory;
    let main = match project.template {
        Template::Counter => COUNTER,
        Template::Blank => BLANK,
    };
    write(&root.join("main.luau"), main)?;
    write(&root.join(".luaurc"), LUAURC)?;
    prepare(root)?;
    if project.vscode {
        write(&root.join(".vscode/settings.json"), VSCODE)?;
    }
    let mut ignored = String::from(".clover/\n");
    if project.extension {
        let manifest = format!(
            "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nclover = {{ git = \"https://github.com/kotdes/clover\" }}\nmlua = {{ version = \"0.12.2\", features = [\"luau\"] }}\n",
            package_name(root)
        );
        write(&root.join("Cargo.toml"), &manifest)?;
        write(&root.join("src/main.rs"), EXTENSION_MAIN)?;
        ignored.push_str("target/\n");
    }
    write(&root.join(".gitignore"), &ignored)
}

fn start_repository(directory: &Path) -> Result<(), String> {
    let status = Command::new("git")
        .arg("init")
        .arg("--quiet")
        .current_dir(directory)
        .status()
        .map_err(|err| format!("cannot run git: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("git init failed".into())
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let options = parse(args)?;
    if let Some(directory) = &options.directory {
        check_directory(directory)?;
    }
    let interactive = !options.yes && io::stdin().is_terminal() && io::stderr().is_terminal();
    let project = if interactive {
        ask(options).map_err(|err| match err.kind() {
            io::ErrorKind::Interrupted => "cancelled".to_string(),
            _ => err.to_string(),
        })?
    } else {
        Project {
            directory: options.directory.ok_or(USAGE)?.into(),
            template: options.template.unwrap_or_default(),
            vscode: options.vscode.unwrap_or(true),
            extension: options.extension.unwrap_or(false),
            git: options.git.unwrap_or(true),
        }
    };
    generate(&project)?;
    if project.git {
        if let Err(err) = start_repository(&project.directory) {
            eprintln!("{err}");
        }
    }
    let run = if project.extension {
        "cargo run -- main.luau --watch"
    } else {
        "clover main.luau --watch"
    };
    let next = format!(
        "cd {} && {run}\nAfter cloning it or updating Clover, run `clover prepare` for the editor.",
        project.directory.display()
    );
    if interactive {
        cliclack::outro(next).map_err(|err| err.to_string())?;
    } else {
        println!("{next}");
    }
    Ok(())
}
