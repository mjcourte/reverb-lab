//! Bundler for the plugin crates.
//!
//!     cargo xtask bundle reverb-plugin --release   one bundle, with the default flags
//!     cargo xtask bundle-variants [avx2]           every instruction set, or just one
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
        Some("bundle-variants") => {
            let only = std::env::args().nth(2);
            return bundle_variants(only.as_deref());
        }
        Some("render") => return render(),
        Some("background") => return background(),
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

/// Which application a name on the command line asks for.
fn parse_application(arg: &str) -> Option<reverb_plugin::Application> {
    let arg = arg.strip_prefix("lab:").unwrap_or(arg).to_lowercase();
    reverb_plugin::Application::ALL
        .into_iter()
        .find(|app| app.label().to_lowercase().starts_with(&arg))
}

/// Regenerate the editor's background art into `crates/reverb-plugin/res/`.
///
/// `cargo xtask background [WIDTHxHEIGHT] [seed]`. The size defaults to whatever
/// `assets::SIZE` currently claims, so running it with no arguments redraws the same
/// window at a new seed; passing a size is how the window changes size, and the point of
/// generating the art at all. `assets::SIZE` still has to be edited to match — it is a
/// claim the tests check against the files, so it is deliberately not written from here.
fn background() -> nice_plug_xtask::Result<()> {
    let mut size = reverb_plugin::assets::SIZE;
    let mut seed = 7u64;
    for arg in std::env::args().skip(2) {
        match arg.parse::<u64>() {
            Ok(n) => seed = n,
            Err(_) => size = parse_size(&arg)?,
        }
    }

    // One file. The light finish went with the `Finish` enum: the editor is built for a
    // dark ground and pins its visuals to match, so a second artwork was three megabytes
    // of noise nothing ever showed.
    let name = "bg-dark.png";
    let png = reverb_plugin::background::png(size.0, size.1, seed)
        .map_err(|e| anyhow::anyhow!("encoding {name} failed: {e}"))?;
    let path = Path::new("crates/reverb-plugin/res").join(name);
    std::fs::write(&path, &png)?;
    println!(
        "{} - {}x{}, {} KiB",
        path.display(),
        size.0,
        size.1,
        png.len() / 1024
    );
    if size != reverb_plugin::assets::SIZE {
        println!(
            "note: assets::SIZE still says {}x{}; edit it to {}x{} or the artwork will \
             not decode",
            reverb_plugin::assets::SIZE.0,
            reverb_plugin::assets::SIZE.1,
            size.0,
            size.1
        );
    }
    Ok(())
}

/// Write a picture of the editor to `target/render/editor.png`.
///
/// The point is that a layout change becomes something you can look at without building
/// a bundle and opening a host (R48).
fn render() -> nice_plug_xtask::Result<()> {
    // Either argument, in either order: a size, because the panels are resizable and the
    // interesting question is usually what one does at some size other than the one it
    // opens at, and a target, because what each front end shows is a layout question that
    // should not need a host to answer either (R48, ADR-0053).
    let mut front_end = None;
    let mut application = None;
    let mut size = None;
    for arg in std::env::args().skip(2) {
        if let Some(fe) = parse_front_end(&arg) {
            front_end = Some(fe);
            continue;
        }
        if let Some(app) = parse_application(&arg) {
            application = Some(app);
            continue;
        }
        size = Some(parse_size(&arg)?);
    }

    let out = Path::new("target/render");
    std::fs::create_dir_all(out)?;

    // Which target was chosen is printed rather than left implicit, because `delay` names
    // both a front end and one of the Lab's columns. A bare name resolves to the front
    // end, since ADR-0053's Delay plugin is what the Lab's Delay column is on the way to
    // being replaced by; `lab:delay` asks for the column.
    let (path, width, height, png) = match (front_end, application) {
        (Some(fe), _) => {
            let size = size.unwrap_or_else(|| fe.default_size());
            let (w, h, png) = fe
                .render_png(size)
                .map_err(|e| anyhow::anyhow!("rendering the {} panel failed: {e}", fe.label()))?;
            (out.join(format!("{}.png", fe.label())), w, h, png)
        }
        (None, app) => {
            let params = reverb_plugin::ReverbLabParams::default();
            if let Some(app) = app {
                params
                    .application
                    .store(app.to_u32(), std::sync::atomic::Ordering::Relaxed);
            }
            let size = size.unwrap_or(reverb_plugin::DEFAULT_EDITOR_SIZE);
            let (w, h, png) = reverb_plugin::headless::render_png(&params, size)
                .map_err(|e| anyhow::anyhow!("rendering the editor failed: {e}"))?;
            (out.join("editor.png"), w, h, png)
        }
    };

    std::fs::write(&path, &png)?;
    println!(
        "{} - {width}x{height}, {} KiB",
        path.display(),
        png.len() / 1024
    );
    Ok(())
}

/// Which front end a name on the command line asks for, if any.
///
/// Checked before [`parse_application`], and `lab:` is how the Lab's own columns are asked
/// for past the one name they share.
fn parse_front_end(arg: &str) -> Option<reverb_plugin::headless::FrontEnd> {
    if arg.starts_with("lab:") {
        return None;
    }
    reverb_plugin::headless::FrontEnd::ALL
        .into_iter()
        .find(|fe| fe.label().starts_with(&arg.to_lowercase()))
}

/// Build the per-microarchitecture bundles, or just the one named.
///
/// The filter matches a substring of either the bundle name or the target-cpu level, so
/// `avx2` and `v3` both pick the same variant. It exists because a host scans a folder
/// and offers everything in it: two variants of one plugin in the path are two entries
/// that look alike, differ only in which machines they run on, and share a class id — so
/// a project saved with either opens with the other, and picking the wrong one is a
/// crash rather than a message (ADR-0025).
fn bundle_variants(filter: Option<&str>) -> nice_plug_xtask::Result<()> {
    let out = Path::new("target/bundled");
    std::fs::create_dir_all(out)?;

    let wanted: Vec<_> = VARIANTS
        .iter()
        .filter(|(name, cpu)| match filter {
            Some(f) => name.contains(f) || cpu.contains(f),
            None => true,
        })
        .collect();
    if wanted.is_empty() {
        let names: Vec<_> = VARIANTS.iter().map(|(n, c)| format!("{n} ({c})")).collect();
        anyhow::bail!(
            "no variant matches {:?}; this project builds: {}",
            filter.unwrap_or_default(),
            names.join(", ")
        );
    }

    for &&(name, cpu) in &wanted {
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
