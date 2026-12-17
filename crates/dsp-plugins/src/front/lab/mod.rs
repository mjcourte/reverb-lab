//! The Lab: every column and every preset family at once.
//!
//! | file | what |
//! | --- | --- |
//! | `params` | the Lab's view of the parameter set, which is all of it |
//! | `plugin` | what the host loads, and what it does to a block |
//! | `presets` | the named starting points |
//!
//! `README.md`.

mod params;
mod plugin;
pub(crate) mod presets;
#[cfg(test)]
mod tests;

pub use plugin::{BitShopLab, TITLE};
