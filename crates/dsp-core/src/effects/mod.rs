//! Components: whole effects that know nothing about the chain they are put in.
//!
//! This tier and [`instrument`](crate::instrument) divide on one question, and it is not
//! how complete a thing is. **A component here would serve a different instrument
//! unchanged; nothing here knows the order of the stages.** That is what puts the assembled
//! chains one tier up, even though several of them are as self-contained as these are.
//!
//! Built from [`primitives`](crate::primitives). [`stereo_delay::StereoDelay`] is large
//! enough to own a folder. `README.md` is the folder's reasoning, including what the
//! network could not reach and why each of those obstructions is arithmetic rather than
//! taste.
//!
//! [`spring::Spring`] is a dispersive delay line, one operator. The tank built from three
//! of them, with the amplifier stages around it, is
//! [`instrument::spring_tank::SpringTank`](crate::instrument::spring_tank::SpringTank),
//! which is an arrangement and so lives a tier up. Both get called a spring tank in
//! conversation; only one of them is one.

pub mod lineage;
pub mod micropitch;
pub mod phaser;
pub mod resynth;
pub mod ringmod;
pub mod spring;
pub mod stereo_delay;
pub mod tremolo;
