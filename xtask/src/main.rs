//! Bundler for the plugin crates.
//!
//!     cargo xtask bundle reverb-plugin --release
//!
//! Produces `target/bundled/<name>.vst3` (a proper VST3 bundle directory) and
//! `target/bundled/<name>.clap` alongside it.
fn main() -> nice_plug_xtask::Result<()> {
    nice_plug_xtask::main()
}
