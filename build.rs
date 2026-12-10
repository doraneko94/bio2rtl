// Bundle the same technology files and C demo inputs that a source checkout uses.
use std::{env, fmt::Write, fs, io, path::Path};

fn collect(dir: &Path, files: &mut Vec<std::path::PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut files = Vec::new();
    for dir in ["technology", "examples"] {
        println!("cargo:rerun-if-changed={dir}");
        collect(Path::new(dir), &mut files)?;
    }
    files.retain(|p| {
        p.starts_with("technology") || p.ends_with("bio_sim/main.c") || p.ends_with("bio2rtl.toml")
    });
    files.sort();
    let mut assets = String::from("&[\n");
    for file in files {
        let name = file
            .to_str()
            .expect("asset path is UTF-8")
            .replace('\\', "/");
        writeln!(
            assets,
            "({name:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {name:?}))),"
        )
        .unwrap();
    }
    assets.push_str("]\n");
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("assets.rs"),
        assets,
    )
}
