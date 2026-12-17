//! Chains: one assembled instrument, and what it can be set to.
//!
//! This tier and [`effects`](crate::effects) divide on one question. **A component below
//! would serve a different instrument unchanged; everything here names this one, or knows
//! the order of its stages.** It is in the core rather than in the plugin so that
//! `dsp-measure` can play the assembled thing and not only its parts (`README.md`, R53).
//!
//! **One of the suite's thirteen front ends, not the suite.** [`engine`] is the chain the
//! Lab and the Reverb are views of and the one `dsp-measure` drives; the other eleven are
//! chains over the components below, assembling what each needs and no engine at all
//! (ADR-0053). So [`settings`] describes this chain rather than the parameter space a
//! player meets, and a stage no panel draws does not belong in it.
//!
//! [`engine`] is the chain, and the only module in this crate allowed to know the order of
//! the stages. [`settings`] is what that chain is set to, [`presets`] are named settings,
//! and [`regions`] names volumes in the space the settings span.
//!
//! [`tank`] and [`spring_tank`] are the arrangements. Both are as self-contained as
//! anything in [`effects`](crate::effects), which is why the dividing line is not
//! completeness: a pair of amplifier stages bookending a network is a *placement* of one
//! device, and [`spring_tank::SpringTank`] is three
//! [`Spring`](crate::effects::spring::Spring)s inside that pair. Each names a guitar
//! amplifier, so each belongs in the tier allowed to (`tank/README.md`).

pub mod engine;
pub mod presets;
pub mod regions;
pub mod settings;
pub mod spring_tank;
pub mod tank;
