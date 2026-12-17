//! Bundler for the plugin crate.
//!
//!     cargo xtask bundle dsp-plugins --release   target/bundled/<name>.{vst3,clap}
//!     cargo xtask render [WIDTHxHEIGHT]          target/render/editor.png
//!
//! The `.vst3` is a proper VST3 bundle directory and the `.clap` sits alongside it. The
//! `<name>` is read from `bundler.toml` at the workspace root rather than taken from the
//! package, so it is not spelled here a second time (ADR-0055).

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
    let mut size = None;
    for arg in std::env::args().skip(2) {
        if let Some(fe) = parse_front_end(&arg) {
            front_end = Some(fe);
            continue;
        }
        if arg == "swatch" {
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
    // `swatch` is not a plugin: it is the shared widgets on their own, which is how a
    // change to one is looked at without rebuilding a front end that happens to use it.
    if std::env::args().skip(2).any(|a| a == "swatch") {
        let size = size.unwrap_or((520, 470));
        let (w, h, png) = dsp_plugins::headless::render_swatch_png(size)
            .map_err(|e| anyhow::anyhow!("rendering the swatch failed: {e}"))?;
        let path = out.join("swatch.png");
        std::fs::write(&path, &png)?;
        println!("{} - {w}x{h}, {} KiB", path.display(), png.len() / 1024);
        return Ok(());
    }

    let (path, width, height, png) = match front_end {
        Some(fe) => {
            let size = size.unwrap_or_else(|| fe.default_size());
            let (w, h, png) = fe
                .render_png(size)
                .map_err(|e| anyhow::anyhow!("rendering the {} panel failed: {e}", fe.label()))?;
            (out.join(format!("{}.png", fe.label())), w, h, png)
        }
        None => {
            let params = dsp_plugins::LabParams::default();
            let size = size.unwrap_or(dsp_plugins::DEFAULT_EDITOR_SIZE);
            let (w, h, png) = dsp_plugins::headless::render_png(&params, size)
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
/// The Lab's columns used to be selectable here too, back when `Application` made four
/// views of one window. They are plugins of their own now, so a name is a front end or
/// it is the Lab.
fn parse_front_end(arg: &str) -> Option<dsp_plugins::headless::FrontEnd> {
    dsp_plugins::headless::FrontEnd::ALL
        .into_iter()
        .find(|fe| fe.label().starts_with(&arg.to_lowercase()))
}
