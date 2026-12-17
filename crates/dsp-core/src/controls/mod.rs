//! The control macros: one axis each, driving several settings through staged knees.
//!
//! Three knobs that move many parameters at once — density walking from a delay to a wash,
//! character's flavour and amount, tone's decay colour. This is the only tier allowed to
//! reach sideways into several components at once, which is the whole point of it. There is
//! deliberately no `Macro` trait; what they share is testing, and that lives in the
//! test-only `checks` module. `README.md` is the folder's reasoning, and `character/` has
//! its own.

pub mod character;
#[cfg(test)]
pub mod checks;
pub mod delay;
pub mod density;
pub mod tone;
