//! Bundler for the plugin crate.
//!
//!     cargo xtask bundle dsp-plugins --release   target/bundled/<name>.{vst3,clap}
//!     cargo xtask render [PANEL] [WIDTHxHEIGHT]  target/render/<panel>.png, the Lab by default
//!     cargo xtask render swatch[:PAGE]           target/render/swatches/<page>.png
//!
//! The `.vst3` is a proper VST3 bundle directory and the `.clap` sits alongside it. The
//! `<name>` is read from `bundler.toml` at the workspace root rather than taken from the
//! package, so it is not spelled here a second time (ADR-0055).

use dsp_plugins::headless::{FrontEnd, SwatchPage};
use std::path::Path;

fn main() -> nice_plug_xtask::Result<()> {
    if let Some("render") = std::env::args().nth(1).as_deref() {
        return render();
    }
    nice_plug_xtask::main()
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
    Ok(())
}

/// Which panel a name on the command line asks for, if any.
fn parse_front_end(arg: &str) -> Option<FrontEnd> {
    FrontEnd::ALL
        .into_iter()
        .find(|fe| fe.label().starts_with(&arg.to_lowercase()))
}
