//! Lists the panel sources, so the glyph scan cannot miss one.
//!
//! `headless`'s harvester reads string literals out of the source that draws them, because
//! nothing enumerates a label at run time. Which files it reads is not a hand-written list,
//! because a new sibling file left out of one is silently unscanned, and the test still
//! passes, having proved less than it claims.
//!
//! `tests.rs` is skipped. An assertion message is not a label, and it is the one kind of
//! literal in these folders that no panel can draw.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The folders whose literals can reach a label.
const ROOTS: [&str; 2] = ["front", "editor"];

fn main() {
    let src = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src");
    let mut found = Vec::new();
    for root in ROOTS {
        let dir = src.join(root);
        println!("cargo:rerun-if-changed={}", dir.display());
        collect(&dir, root, &mut found);
    }
    found.sort();

    let mut out = String::from(
        "/// Every panel source, as served path and contents, gathered by `build.rs`.\n\
         static SOURCES: &[(&str, &str)] = &[\n",
    );
    for (served, path) in &found {
        writeln!(out, "    ({served:?}, include_str!({path:?})),").unwrap();
    }
    out.push_str("];\n");

    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("panel_sources.rs");
    std::fs::write(&dest, out).unwrap();
}

/// Every `.rs` file under `dir`, as the path it is served at and its path on disk.
fn collect(dir: &Path, served: &str, out: &mut Vec<(String, String)>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            collect(&path, &format!("{served}/{name}"), out);
        } else if name.ends_with(".rs") && name != "tests.rs" {
            println!("cargo:rerun-if-changed={}", path.display());
            out.push((
                format!("{served}/{name}"),
                path.to_string_lossy().into_owned(),
            ));
        }
    }
}
