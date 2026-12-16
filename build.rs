use std::{env, fs, path::Path, path::PathBuf};

fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(directory).expect("read src/luau");
    for entry in entries {
        let path = entry.expect("read an entry of src/luau").path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.file_name().is_some_and(|name| name != ".DS_Store") {
            files.push(path);
        }
    }
}

fn hash(state: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(state, |state, byte| {
        (state ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn main() {
    println!("cargo:rerun-if-changed=src/luau");

    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest folder"));
    let library = root.join("src/luau");
    let mut files = Vec::new();
    collect(&library, &mut files);
    files.sort();

    let mut digest = 0xcbf2_9ce4_8422_2325;
    let mut table = String::new();
    for file in &files {
        let name = file
            .strip_prefix(&library)
            .expect("a file inside src/luau")
            .to_string_lossy()
            .replace('\\', "/");
        digest = hash(digest, name.as_bytes());
        digest = hash(digest, &fs::read(file).expect("read a Luau module"));
        let path = file.to_string_lossy();
        table.push_str(&format!("    ({name:?}, include_bytes!({path:?})),\n"));
    }

    let output = PathBuf::from(env::var("OUT_DIR").expect("output folder")).join("library.rs");
    fs::write(
        output,
        format!(
            "const HASH: &str = \"{digest:016x}\";\nstatic FILES: &[(&str, &[u8])] = &[\n{table}];\n"
        ),
    )
    .expect("write library.rs");
}
