//! Drawing a panel without a host, a window, or a GPU.
//!
//! `frame` runs one real frame of the real layout against a bare `egui::Context`, which is
//! enough to ask what a panel would draw and whether the font it needs is actually there.
//! Not a mock: the layout that runs is the one that ships, down to the widget, and what is
//! stubbed is the host on the other side of it.
//!
//! | file | what |
//! | --- | --- |
//! | `gui` | the host stand-in a frame reports its gestures to |
//! | `lab` | one frame of the Lab's panel, and the two-pass frame every panel uses |
//! | `front` | every panel in the suite, by name, and each one as a PNG |
//! | `text` | every string a panel can put on screen |
//! | `host` | one front end playing audio, for a test or a benchmark |
//! | `fingerprint` | one front end's output as one number, to hold a refactor to |
//! | `swatch` | every state of one widget, side by side, and the sketches |
//!
//! `README.md`.

mod fingerprint;
mod front;
mod gui;
mod host;
mod lab;
mod swatch;
#[cfg(test)]
mod tests;
pub(crate) mod text;

pub use fingerprint::fingerprint;
pub use front::{render_lab_tab_png, FrontEnd, MAX_HEIGHT, TALL};
#[cfg(test)]
pub(crate) use gui::OfflineGui;
pub use host::{Rig, StereoBlock};
pub use lab::{frame, frame_with};
pub use swatch::{render_swatch_png, SwatchPage};
pub use text::drawable_text;
