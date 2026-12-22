//! Bundler for the plugin crate.
//!
//!     cargo xtask bundle dsp-plugins --release   target/bundled/<name>.{vst3,clap}
//!     cargo xtask render [PANEL] [WIDTHxHEIGHT]  target/render/<panel>.png, the Lab by default
//!     cargo xtask render swatch[:PAGE]           target/render/swatches/<page>.png
//!     cargo xtask fingerprint [PANEL] [ID=VALUE] one hash of the output per front end
//!     cargo xtask check                          the bar in CONTRIBUTING.md, stopping at a failure
//!     cargo xtask package                        target/package/<release>.zip, docs/RELEASING.md
//!     cargo xtask bench <core|plugin> [-- ARGS]  crates/dsp-bench/results/<machine>.csv
//!
//! The `.vst3` is a proper VST3 bundle directory and the `.clap` sits alongside it. The
//! `<name>` is read from `bundler.toml` at the workspace root rather than taken from the
//! package, so it is not spelled here a second time (ADR-0055).

mod bench;
mod package;

use dsp_plugins::headless::{FrontEnd, SwatchPage};
use std::path::Path;
use std::process::{Command, Stdio};

fn main() -> nice_plug_xtask::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("render") => render(),
        Some("fingerprint") => fingerprint(),
        Some("check") => check(),
        Some("package") => package::package(),
        Some("bench") => bench::bench(),
        _ => nice_plug_xtask::main(),
    }
}

/// The toolchain `rust-version` in the workspace manifest names, which the last step builds with.
const MSRV: &str = "1.95";

/// Run the bar in order and stop at the first step that fails.
///
/// The steps build into `target/debug` and the xtask runs from `target/xtask`, so none of
/// them relinks the executable running them, which Windows would refuse.
fn check() -> nice_plug_xtask::Result<()> {
    // `CARGO` is the cargo that launched this xtask, so the steps use the same toolchain.
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let steps: [(&str, Vec<&str>); 4] = [
        ("fmt", vec!["fmt", "--all", "--check"]),
        (
            "clippy",
            vec![
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("test", vec!["test", "--workspace", "--lib"]),
        ("doc", vec!["doc", "--workspace", "--no-deps"]),
    ];
    for (name, args) in steps {
        println!("== check: {name}");
        let status = Command::new(&cargo)
            .args(&args)
            .env("RUSTDOCFLAGS", "-D warnings")
            .status()?;
        if !status.success() {
            anyhow::bail!("check failed at `{name}`: cargo {}", args.join(" "));
        }
    }

    println!("== check: msrv {MSRV}");
    let installed = Command::new("rustup")
        .args(["run", MSRV, "rustc", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !installed {
        anyhow::bail!("check failed at `msrv`: install it with `rustup toolchain install {MSRV}`");
    }
    // Plain `cargo`, the rustup proxy, because only the proxy understands `+toolchain`.
    let toolchain = format!("+{MSRV}");
    let status = Command::new("cargo")
        .args([toolchain.as_str(), "check", "--workspace"])
        .status()?;
    if !status.success() {
        anyhow::bail!("check failed at `msrv`: the workspace does not build on {MSRV}");
    }

    for warning in FrontEnd::ALL.into_iter().filter_map(FrontEnd::tall_warning) {
        println!("{warning}");
    }
    println!("== check: clean. Re-run the measurement bins the change touches.");
    Ok(())
}

fn parse_size(arg: &str) -> nice_plug_xtask::Result<(u32, u32)> {
    let (w, h) = arg
        .split_once(['x', 'X'])
        .ok_or_else(|| anyhow::anyhow!("expected WIDTHxHEIGHT, got {arg}"))?;
    Ok((w.trim().parse()?, h.trim().parse()?))
}

/// Write a picture of one panel to `target/render/<panel>.png`.
///
/// The point is that a layout change becomes something you can look at without building
/// a bundle and opening a host.
fn render() -> nice_plug_xtask::Result<()> {
    // Either argument, in either order: a size, because the panels are resizable and the
    // interesting question is usually what one does at some size other than the one it
    // opens at, and a panel, because what each front end shows is a layout question that
    // should not need a host to answer either (ADR-0053).
    let mut front_end = FrontEnd::Lab;
    let mut swatch = None;
    let mut size = None;
    for arg in std::env::args().skip(2) {
        // Before the front ends, and before a size: an unrecognised argument falls
        // through to `parse_size` and errors, so a page's name has to be claimed here.
        if let Some(page) = SwatchPage::parse(&arg) {
            swatch = Some(page);
            continue;
        }
        if let Some(fe) = parse_front_end(&arg) {
            front_end = fe;
            continue;
        }
        size = Some(parse_size(&arg)?);
    }

    let out = Path::new("target/render");
    std::fs::create_dir_all(out)?;

    // `swatch` is not a plugin: it is the shared widgets on their own, which is how a
    // change to one is looked at without rebuilding a front end that happens to use it.
    if let Some(page) = swatch {
        let swatches = out.join("swatches");
        std::fs::create_dir_all(&swatches)?;
        let size = size.unwrap_or_else(|| page.default_size());
        let (w, h, png) = dsp_plugins::headless::render_swatch_png(page, size)
            .map_err(|e| anyhow::anyhow!("rendering the {} swatch failed: {e}", page.label()))?;
        let path = swatches.join(format!("{}.png", page.label()));
        std::fs::write(&path, &png)?;
        println!("{} - {w}x{h}, {} KiB", path.display(), png.len() / 1024);
        return Ok(());
    }

    let fe = front_end;
    let size = size.unwrap_or_else(|| fe.default_size());
    let (width, height, png) = fe
        .render_png(size)
        .map_err(|e| anyhow::anyhow!("rendering the {} panel failed: {e}", fe.label()))?;
    let path = out.join(format!("{}.png", fe.label()));

    std::fs::write(&path, &png)?;
    println!(
        "{} - {width}x{height}, {} KiB",
        path.display(),
        png.len() / 1024
    );
    // The Lab opens on its first tab, so the others are drawn beside it, each at the
    // window the Lab opens at.
    if fe == FrontEnd::Lab {
        for tab in dsp_plugins::editor::LabTab::ALL {
            let (w, h, png) = dsp_plugins::headless::render_lab_tab_png(tab, size)
                .map_err(|e| anyhow::anyhow!("rendering the Lab's {tab:?} tab failed: {e}"))?;
            let path = out.join(format!("lab-{}.png", tab.label().to_lowercase()));
            std::fs::write(&path, &png)?;
            println!("{} - {w}x{h}, {} KiB", path.display(), png.len() / 1024);
        }
    }
    if let Some(warning) = fe.tall_warning() {
        println!("{warning}");
    }
    Ok(())
}

/// Which panel a name on the command line asks for, if any.
/// Print each front end's output as one hash, before and after a change that is meant to
/// leave the sound alone (`dsp_plugins::headless::fingerprint`).
///
/// Every front end at its defaults, or one panel, with any parameters set by id in their
/// own units, so a path the defaults leave off can be held too:
/// `cargo xtask fingerprint cascade cslen=4 csfb=0.6`. Run in release, since a debug build
/// plays every front end four seconds at a time very slowly.
fn fingerprint() -> nice_plug_xtask::Result<()> {
    let mut front_ends = FrontEnd::ALL.to_vec();
    let mut set = Vec::new();
    for arg in std::env::args().skip(2) {
        if let Some((id, value)) = arg.split_once('=') {
            let value: f32 = value
                .parse()
                .map_err(|_| anyhow::anyhow!("`{arg}`: {value} is not a number"))?;
            set.push((id.to_owned(), value));
        } else if let Some(fe) = parse_front_end(&arg) {
            front_ends = vec![fe];
        } else {
            anyhow::bail!("`{arg}` is neither a panel nor an id=value");
        }
    }
    let set: Vec<(&str, f32)> = set.iter().map(|(id, v)| (id.as_str(), *v)).collect();
    for fe in front_ends {
        println!("{:<11} {:016x}", fe.label(), fe.fingerprint(&set));
    }
    Ok(())
}

fn parse_front_end(arg: &str) -> Option<FrontEnd> {
    FrontEnd::ALL
        .into_iter()
        .find(|fe| fe.label().starts_with(&arg.to_lowercase()))
}
