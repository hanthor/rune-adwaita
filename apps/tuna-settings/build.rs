//! Lists the icons in `data/icons` for the app to embed.

use std::fmt::Write;
use std::path::Path;

fn main() {
    let folder = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("data/icons");
    println!("cargo::rerun-if-changed={}", folder.display());
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    files.sort();
    let mut list = String::from("pub const ICONS: &[(&str, &str)] = &[\n");
    for file in files
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "svg"))
    {
        let name = file.file_stem().unwrap().to_str().unwrap();
        writeln!(list, "({name:?}, include_str!({file:?})),").unwrap();
    }
    list.push_str("];\n");
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(Path::new(&out).join("icons.rs"), list).unwrap();
}
