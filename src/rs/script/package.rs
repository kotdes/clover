use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use mlua::chunk::Compiler;

pub fn compile_luau_tree(source: &Path, output: &Path) -> Result<(), String> {
    if !source.is_dir() {
        return Err(format!(
            "source directory does not exist: {}",
            source.display()
        ));
    }

    let mut files = Vec::new();
    collect_files(source, &mut files)?;
    files.sort();

    fs::create_dir_all(output)
        .map_err(|err| format!("cannot create {}: {err}", output.display()))?;
    if fs::read_dir(output)
        .map_err(|err| format!("cannot read {}: {err}", output.display()))?
        .next()
        .is_some()
    {
        return Err(format!(
            "output directory is not empty: {}",
            output.display()
        ));
    }

    let compiler = Compiler::new().set_optimization_level(2).set_debug_level(0);
    let mut destinations = HashSet::new();

    for path in files {
        let relative = path
            .strip_prefix(source)
            .map_err(|err| format!("cannot make {} relative to source: {err}", path.display()))?;
        let destination = output.join(relative);
        let extension = path.extension().and_then(|ext| ext.to_str());
        if matches!(extension, Some("luau" | "lua")) {
            let destination = destination.with_extension("luac");
            if !destinations.insert(destination.clone()) {
                return Err(format!(
                    "multiple Luau modules map to {}",
                    destination.display()
                ));
            }
            let bytecode = compiler
                .compile(
                    &fs::read(&path)
                        .map_err(|err| format!("cannot read {}: {err}", path.display()))?,
                )
                .map_err(|err| format!("cannot compile {}: {err}", path.display()))?;
            let parent = destination
                .parent()
                .ok_or_else(|| format!("invalid output path: {}", destination.display()))?;
            fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
            fs::write(&destination, bytecode)
                .map_err(|err| format!("cannot write {}: {err}", destination.display()))?;
        } else {
            if !destinations.insert(destination.clone()) {
                return Err(format!("multiple files map to {}", destination.display()));
            }
            let parent = destination
                .parent()
                .ok_or_else(|| format!("invalid output path: {}", destination.display()))?;
            fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
            fs::copy(&path, &destination).map_err(|err| {
                format!(
                    "cannot copy {} to {}: {err}",
                    path.display(),
                    destination.display()
                )
            })?;
        }
    }

    Ok(())
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(directory)
        .map_err(|err| format!("cannot read {}: {err}", directory.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|err| format!("cannot read entry in {}: {err}", directory.display()))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|err| format!("cannot inspect {}: {err}", path.display()))?;
        if kind.is_dir() {
            collect_files(&path, files)?;
        } else if kind.is_file() {
            files.push(path);
        } else {
            return Err(format!("unsupported file type: {}", path.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlua::{Lua, Table, chunk::ChunkMode};

    #[test]
    fn compiles_luau_tree_and_copies_non_script_files() {
        let root = std::env::temp_dir().join(format!("clover-package-test-{}", std::process::id()));
        let source = root.join("source");
        let output = root.join("output");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::write(
            source.join("main.luau"),
            "return { frame = function() return { 0, 0, 0, 1 } end }",
        )
        .unwrap();
        fs::write(source.join("nested/module.luau"), "return { value = 42 }").unwrap();
        fs::write(source.join(".luaurc"), r#"{"languageMode":"strict"}"#).unwrap();

        compile_luau_tree(&source, &output).unwrap();

        assert!(!output.join("nested/module.luau").exists());
        assert_eq!(
            fs::read(output.join(".luaurc")).unwrap(),
            br#"{"languageMode":"strict"}"#
        );
        let bytecode = fs::read(output.join("nested/module.luac")).unwrap();
        let lua = Lua::new();
        let value: i64 = lua
            .load(bytecode.clone())
            .set_mode(ChunkMode::Binary)
            .eval::<mlua::Table>()
            .unwrap()
            .get("value")
            .unwrap();
        assert_eq!(value, 42);
        lua.globals()
            .set(
                "require",
                lua.create_require_function(crate::require::Requirer::new(output.clone()))
                    .unwrap(),
            )
            .unwrap();
        let module: Table = lua
            .load("return require('./nested/module')")
            .set_name(format!("@{}", output.join("main.luac").display()))
            .eval()
            .unwrap();
        assert_eq!(module.get::<i64>("value").unwrap(), 42);
        crate::script::Script::load(
            &output.join("main.luac"),
            std::rc::Rc::new(std::cell::RefCell::new(crate::fonts::Fonts::default())),
            std::rc::Rc::new(std::cell::RefCell::new(crate::images::Images::default())),
            None,
            &[],
        )
        .unwrap();

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_nonempty_output_directory() {
        let root = std::env::temp_dir().join(format!(
            "clover-package-nonempty-test-{}",
            std::process::id()
        ));
        let source = root.join("source");
        let output = root.join("output");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&output).unwrap();
        fs::write(output.join("existing"), "").unwrap();

        assert!(compile_luau_tree(&source, &output).is_err());

        fs::remove_dir_all(root).unwrap();
    }
}
