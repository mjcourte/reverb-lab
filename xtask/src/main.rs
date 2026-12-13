//! Bundler for the plugin crates.
//!
//!     cargo xtask bundle reverb-plugin --release   one bundle, with the default flags
//!     cargo xtask bundle-variants                  one bundle per instruction set
//!     cargo xtask render [WIDTHxHEIGHT]            target/render/editor.png
//!
//! Produces `target/bundled/<name>.vst3` (a proper VST3 bundle directory) and
//! `target/bundled/<name>.clap` alongside it.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Bundle name against the microarchitecture level it needs.
///
/// Explicit levels rather than `target-cpu=native`, so the name says what the artifact
/// requires and any machine building it produces the same instruction set. A native build
/// is tied to whoever ran it: one built on this AVX-512 host crashed a Comet Lake machine
/// with an illegal instruction inside half a minute. See ADR-0025.
const VARIANTS: [(&str, &str); 2] = [
    ("reverb-lab-avx2", "x86-64-v3"),
    ("reverb-lab-avx512", "x86-64-v4"),
];

const PACKAGE: &str = "reverb-plugin";

fn main() -> nice_plug_xtask::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("bundle-variants") => return bundle_variants(),
        Some("render") => return render(),
        _ => {}
    }
    nice_plug_xtask::main()
}

/// Write a picture of the editor to `target/render/editor.png`.
///
/// The point is that a layout change becomes something you can look at without building
/// a bundle, installing it, and opening a host — which is what every UI change until now
/// has cost, and why the tofu-box bug in ADR-0021 survived as long as it did. R48.
fn parse_size(arg: &str) -> nice_plug_xtask::Result<(u32, u32)> {
    let (w, h) = arg
        .split_once(['x', 'X'])
        .ok_or_else(|| anyhow::anyhow!("expected WIDTHxHEIGHT, got {arg}"))?;
    Ok((w.trim().parse()?, h.trim().parse()?))
}

fn render() -> nice_plug_xtask::Result<()> {
    let params = reverb_plugin::ReverbLabParams::default();
    // An optional size, because the editor is resizable and the interesting question is
    // usually what it does at some size other than the one it opens at.
    let size = match std::env::args().nth(2) {
        Some(arg) => parse_size(&arg)?,
        None => reverb_plugin::DEFAULT_EDITOR_SIZE,
    };
    let (width, height, png) = reverb_plugin::headless::render_png(&params, size)
        .map_err(|e| anyhow::anyhow!("rendering the editor failed: {e}"))?;

    let out = Path::new("target/render");
    std::fs::create_dir_all(out)?;
    let path = out.join("editor.png");
    std::fs::write(&path, &png)?;

    println!(
        "{} - {width}x{height}, {} KiB",
        path.display(),
        png.len() / 1024
    );
    Ok(())
}

fn bundle_variants() -> nice_plug_xtask::Result<()> {
    let out = Path::new("target/bundled");
    std::fs::create_dir_all(out)?;

    for (name, cpu) in VARIANTS {
        // A target directory per level. Sharing one would make every variant a full
        // rebuild, because changing RUSTFLAGS invalidates the whole cache.
        let target_dir = PathBuf::from("target/variants").join(cpu);
        println!("\n=== {name}: target-cpu={cpu} ===");
        let status = Command::new(env!("CARGO"))
            .args(["xtask", "bundle", PACKAGE, "--release"])
            .env("RUSTFLAGS", format!("-C target-cpu={cpu}"))
            .env("CARGO_TARGET_DIR", &target_dir)
            .status()?;
        if !status.success() {
            anyhow::bail!("{name}: bundling failed ({status})");
        }

        let built = target_dir.join("bundled");
        copy(
            &built.join(format!("{PACKAGE}.clap")),
            &out.join(format!("{name}.clap")),
        )?;

        // A VST3 bundle is a directory whose inner binary is named after it, so renaming
        // one means renaming both. The architecture directory is read rather than spelled
        // out, since only the bundler knows what it calls this platform.
        let contents = built.join(format!("{PACKAGE}.vst3")).join("Contents");
        let arch = sole_directory(&contents)?;
        let into = out
            .join(format!("{name}.vst3"))
            .join("Contents")
            .join(arch.file_name().expect("a directory has a name"));
        std::fs::create_dir_all(&into)?;
        copy(
            &arch.join(format!("{PACKAGE}.vst3")),
            &into.join(format!("{name}.vst3")),
        )?;
    }

    println!("\n  Both bundles are in target/bundled/.");
    println!("  Install ONE of them. They share a VST3 class id and a CLAP id on purpose,");
    println!("  so a project saved with either opens with the other — which also means a");
    println!("  host offered both will list one plugin twice.");
    Ok(())
}

fn sole_directory(of: &Path) -> nice_plug_xtask::Result<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(of)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", of.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir())
        .collect();
    match found.len() {
        1 => Ok(found.remove(0)),
        n => anyhow::bail!(
            "expected one architecture directory in {}, found {n}",
            of.display()
        ),
    }
}

fn copy(from: &Path, to: &Path) -> nice_plug_xtask::Result<()> {
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| anyhow::anyhow!("copying {} to {}: {e}", from.display(), to.display()))
}
