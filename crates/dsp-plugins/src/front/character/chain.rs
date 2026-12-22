//! The block and the medium's loss behind it, which is the whole of the wet path.

use crate::units::Medium;
use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::{Character, OnePoleLp};

/// The damping the signal runs at before a medium darkens it.
///
/// Open, so that no medium is not a tone control nobody asked for. The Tremolo and the
/// Modulation name the same figure for the same reason.
pub(super) const BASE_DAMPING_HZ: f32 = 20_000.0;

/// The character a medium asks of the core, with Clean reaching a clean path through an
/// amount of zero rather than through a sixth set of blocks.
pub(super) fn spine(medium: Medium, amount: f32) -> CharacterSpine {
    match medium.to_core() {
        Some(flavour) => CharacterSpine::new(flavour, amount),
        None => CharacterSpine::new(Flavour::Digital, 0.0),
    }
}

/// A `Character` block, then the one-pole loss `apply_to_block` hands back a scale for.
///
/// One pole, matching the delay's own damping, so a medium is one thing and not two slopes.
pub(super) struct Chain {
    character: Character,
    lp: [OnePoleLp; 2],
    lp_hz: f32,
    sample_rate: f32,
    block_on: bool,
    lp_on: bool,
}

impl Chain {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            character: Character::with_sample_rate(sample_rate),
            lp: [OnePoleLp::new(BASE_DAMPING_HZ, sample_rate); 2],
            lp_hz: BASE_DAMPING_HZ,
            sample_rate,
            block_on: false,
            lp_on: false,
        }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.character.set_sample_rate(sample_rate);
        // Out of step on purpose, so the next `set` redesigns the filter at this rate.
        self.lp_hz = f32::NAN;
    }

    pub fn reset(&mut self) {
        self.character.reset();
        for f in &mut self.lp {
            f.reset();
        }
    }

    /// Once a block, off the controls.
    pub fn set(&mut self, medium: Medium, amount: f32) {
        let settings = spine(medium, amount).apply_to_block(&mut self.character);
        let hz = BASE_DAMPING_HZ * settings.damping_scale;
        if hz != self.lp_hz {
            self.lp_hz = hz;
            for f in &mut self.lp {
                f.set_cutoff(hz, self.sample_rate);
            }
        }
        // Stepped over outright at the clean end, so off is off to the last bit rather
        // than nearly off: `Engine::run` does the same and for the same reason.
        self.block_on = !self.character.is_bypassed();
        self.lp_on = hz < BASE_DAMPING_HZ;
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let (mut l, mut r) = (l, r);
        if self.block_on {
            l = self.character.process(0, l);
            r = self.character.process(1, r);
        }
        if self.lp_on {
            l = self.lp[0].process(l);
            r = self.lp[1].process(r);
        }
        (l, r)
    }
}
