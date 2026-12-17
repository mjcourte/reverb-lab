//! Three allpass forms: one smears time, the others rotate phase.
//!
//! Unit magnitude at every frequency is all they share, and it is what none of them is
//! for. [`SchroederAllpass`] is built on a delay line, and its length is the effect:
//! `H(z) = (z^-M - g) / (1 - g * z^-M)` returns a transient spread over M samples without
//! colouring it. Cascading several with coprime delays is how a sparse set of echoes
//! becomes the dense early section a listener hears as a room rather than as a set of
//! slapbacks.
//!
//! [`LatticeAllpass`] holds one sample and leaves an envelope alone. What it has instead is
//! a phase that swings half a turn across the band, with the crossing placed by a
//! coefficient rather than by a delay length, and that is what puts a notch where a delay
//! line cannot reach. [`StretchedAllpass`] folds that curve into `k` lobes, which is the
//! only way to put a group-delay maximum at an interior frequency.
//!
//! "Allpass" alone names three things, so each carries the name of the man who derived it
//! or of the structure that realises it, and a call site has to say which it means.
//! `README.md` is the folder's reasoning.

pub mod lattice;
pub mod schroeder;
pub mod stretched;

pub use lattice::LatticeAllpass;
pub use schroeder::{SchroederAllpass, MIN_INTERPOLATED_DELAY};
pub use stretched::{peak_for, stretch_for, StretchedAllpass, MAX_STRETCH};
