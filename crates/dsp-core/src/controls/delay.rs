//! Every setting a stereo delay has, as one value, and the one way of applying them.
//!
//! It sits with the macros because applying it *is* a sideways reach: the grain and the
//! clock coupling come from [`CharacterSpine`] and land on the same [`StereoDelay`] as a
//! dozen plain setters. That is what this tier is for, and it is why this cannot live beside
//! the component — `effects` may not reach up into `controls`, and the character spine is up
//! there.
//!
//! It exists because there are now two callers and there was nearly a second
//! implementation. [`crate::Settings::apply_to`] held this inline while the only way to play
//! a delay was to build the whole instrument; the Delay plugin is a chain over
//! [`StereoDelay`] with no [`crate::Engine`] under it and needs the same mapping. Two copies
//! of what a delay time means is the drift `../instrument/README.md` exists to prevent, so
//! the block moved
//! here and both callers ask for it.
//!
//! # The taps are a grid, not a spine
//!
//! This carries `[Tap; MAX_TAPS]` and a count, where [`crate::Settings`] carries the three
//! [`TapSpine`] axes and fills the array on its way here. The reason is a sound the spine
//! cannot describe: the PCM70's Circular Delays wants two hard-panned taps and a centre one
//! with the first trimmed 3 dB, and a spine that lays out even trains has no way to say
//! that (issue #25, recipe in #51). [`Tap`] was made public and `set_taps` made to take a
//! slice for exactly this, and then no control surface ever exposed it. A front end that
//! wants the layout writes the grid; one that wants a train still asks the spine for it.
//!
//! What is deliberately *not* here: where the signal enters, how loud the stage returns, and
//! whether the sides are isolated. Those are routing, and a delay has no opinion about them.
//! A caller that isolates the sides passes a crossfeed of zero rather than telling this what
//! its channel mode is.

use crate::controls::character::CharacterSpine;
use crate::controls::character::Flavour;
use crate::effects::stereo_delay::{Placement, StereoDelay};
use crate::primitives::multitap::{Tap, TapSpine, MAX_TAPS};
use crate::LfoShape;

/// One stereo delay, completely described.
///
/// Times and feedback are per side because two sides with different times decaying over the
/// same span need different gains; see [`StereoDelay::set_feedback_lr`] for the exponent
/// rule that makes that true.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DelaySetting {
    /// Milliseconds per side, already resolved: a division becomes a time before it gets
    /// here, because a tempo is the host's and not the delay's.
    pub time_ms: (f32, f32),
    /// Output-tap offset per side, as a fraction of that side's own time. A fraction and
    /// not a time, so the interleave survives a tempo change: at one half the sides land
    /// perfectly between each other whatever the delay is.
    pub offset: (f32, f32),
    pub feedback: (f32, f32),
    /// Zero where the caller has isolated the sides; see the module header.
    /// How much of the other line reaches each one. `.0` is what the **left** line is
    /// written from the right.
    ///
    /// A pair rather than a scalar because the sides need not agree: at `(0, 1)` the left
    /// keeps its own train and the right carries that same train a lap behind it, with none
    /// of its own. No symmetric setting reaches that (`../effects/README.md`).
    pub crossfeed: (f32, f32),
    pub damping_hz: f32,
    /// Allpass diffusion in the feedback path, 0 to 1.
    ///
    /// Beside damping and not inside `character`, because a diffuser is the geometry of
    /// the medium and the character axis is a choice of device (`character/README.md`,
    /// `../effects/README.md`). A
    /// tape machine in a stairwell is two facts.
    pub diffusion: f32,
    pub flavour: Flavour,
    pub character: f32,
    /// In the loop every repeat passes the blocks again, so grain accumulates as the echo
    /// dies rather than being printed once on the way out (`character/README.md`).
    pub character_in_loop: bool,
    /// The whole array, of which the first `tap_count` are used. Held at full width rather
    /// than as a slice so this stays `Copy` and allocation-free; `apply_to` does the
    /// slicing, as every caller of `set_taps` must.
    pub taps: [Tap; MAX_TAPS],
    pub tap_count: usize,
    pub tap_spread: f32,
    pub mod_depth_ms: f32,
    pub mod_rate_hz: f32,
    pub mod_shape: LfoShape,
    pub mod_skew: f32,
    pub mod_stereo_phase_turns: f32,
    /// Where the sweep sits on the shape axis: -1 triangle, 0 sine, +1 square.
    ///
    /// Beside `mod_shape` rather than in place of it because the two routes reach the same
    /// oscillator and agree at the landmarks: a caller with a named shape sets that and
    /// leaves this at the landmark it names, and a caller with a knob sets the axis after.
    /// `apply_to` writes the named shape first for exactly that reason.
    pub mod_shape_axis: f32,
    /// Shift the sweep off centre without widening it, -1 to 1.
    pub mod_bias: f32,
    /// Mix filtered noise into the sweep, 0 to 1. A blend, not a sum.
    pub mod_jitter: f32,
}

impl Default for DelaySetting {
    /// A plain delay with nothing on it: one tap, one repeat, no grain, no sweep.
    ///
    /// Every figure is [`crate::Settings::default`]'s own, so the two starting points cannot
    /// drift apart; `the_default_setting_matches_the_instruments_own` says so. That includes
    /// a feedback of zero, which is inert rather than musical — a setting that says nothing
    /// about the pattern should mean the delay as it was, and how loud a front end opens its
    /// repeats is that front end's decision and sits on its parameters.
    fn default() -> Self {
        Self {
            time_ms: (250.0, 375.0),
            offset: (0.0, 0.0),
            feedback: (0.0, 0.0),
            crossfeed: (0.0, 0.0),
            damping_hz: 8_000.0,
            diffusion: 0.0,
            flavour: Flavour::Tape,
            character: 0.0,
            character_in_loop: true,
            taps: [Tap::default(); MAX_TAPS],
            tap_count: 1,
            tap_spread: 0.0,
            mod_depth_ms: 0.0,
            mod_rate_hz: 0.3,
            mod_shape: LfoShape::Sine,
            mod_skew: 0.0,
            mod_stereo_phase_turns: 0.25,
            mod_shape_axis: 0.0,
            mod_bias: 0.0,
            mod_jitter: 0.0,
        }
    }
}

impl DelaySetting {
    /// Fill the tap grid from the spine's three axes.
    ///
    /// For a caller that wants a train rather than a layout, and for
    /// [`crate::Settings::apply_to`], which still carries the axes. The count is the
    /// spine's, clamped where it clamps.
    pub fn with_tap_spine(mut self, count: usize, spacing: f32, decay_db: f32) -> Self {
        let spine = TapSpine::new(count, spacing, decay_db);
        self.taps = spine.taps();
        self.tap_count = spine.count();
        self
    }

    /// Put all of this on a delay.
    ///
    /// The order matters in one place: damping goes through the character, which scales it
    /// rather than replacing it and folds in the bucket-brigade clock coupling, so it has
    /// to follow the spine and not precede it. The modulation depth is likewise the sum of
    /// what was asked for and what the medium adds — a transport that slips is the
    /// flavour's own contribution and is not visible on the Depth control.
    pub fn apply_to(&self, delay: &mut StereoDelay) {
        delay.set_times_ms(self.time_ms.0, self.time_ms.1);
        delay.set_offsets_ms(
            self.time_ms.0 * self.offset.0,
            self.time_ms.1 * self.offset.1,
        );
        delay.set_feedback_lr(self.feedback.0, self.feedback.1);
        delay.set_crossfeed_lr(self.crossfeed.0, self.crossfeed.1);
        delay.set_placement(if self.character_in_loop {
            Placement::InLoop
        } else {
            Placement::Post
        });

        // Sliced to the count: the grid is full width whatever is in use, so passing all of
        // it would give every pattern four taps.
        let count = self.tap_count.clamp(1, MAX_TAPS);
        delay.set_taps(&self.taps[..count]);
        delay.set_tap_spread(self.tap_spread);

        delay.set_diffusion(self.diffusion);

        let character = CharacterSpine::new(self.flavour, self.character);
        character.apply_to(delay, self.damping_hz);
        delay.set_mod_skew(self.mod_skew);
        delay.set_modulation(
            self.mod_depth_ms + character.settings().mod_depth_ms,
            self.mod_rate_hz,
            self.mod_shape,
            self.mod_stereo_phase_turns,
        );
        // After `set_modulation`, which takes the named landmark: the axis is the finer
        // statement of the same thing and a caller that set both means the axis.
        delay.set_mod_shape_axis(self.mod_shape_axis);
        delay.set_mod_bias(self.mod_bias);
        delay.set_mod_jitter(self.mod_jitter);
    }
}

#[cfg(test)]
mod tests {

    /// The sweep a `Settings` asks for is the sweep the oscillator runs.
    ///
    /// `apply_to` writes the named landmark and then the axis, the axis being the finer
    /// statement of the same thing. That ordering meant a caller who named a shape and
    /// left the axis alone had the axis's default written over the landmark: every named
    /// square and triangle was heard as a sine, in the Lab's early sweep and in
    /// `dsp-measure --bin lfo` alike. `Settings` carries the axis now, so there is one
    /// way to say it; this is what notices if a second way comes back.
    #[test]
    fn the_shape_a_settings_names_is_the_shape_the_sweep_runs() {
        use crate::Settings;
        // Through `Settings::apply_to`, which is the path that was broken: a test that
        // built the `DelaySetting` by hand would have written both fields and passed.
        for axis in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let mut engine = crate::Engine::new(48_000.0, 512, 4.0, 0.2);
            Settings {
                mod_shape_axis: axis,
                mod_depth_ms: 2.0,
                mod_rate_hz: 1.0,
                ..Settings::base()
            }
            .apply_to(&mut engine);
            assert_eq!(
                engine.delay().mod_shape_axis(),
                axis,
                "an axis of {axis} arrived as {}",
                engine.delay().mod_shape_axis()
            );
        }
    }
    use super::*;

    /// The two starting points are one starting point.
    ///
    /// A delay built from this default and a delay built from the instrument's own have to
    /// be the same delay, or the Delay plugin and the Lab would open on different sounds
    /// while both claiming to open on none.
    #[test]
    fn the_default_setting_matches_the_instruments_own() {
        let s = crate::Settings::default();
        let d = DelaySetting::default();

        assert_eq!(d.time_ms, s.delay_ms);
        assert_eq!(d.offset, s.delay_offset);
        assert_eq!(d.feedback, s.feedback);
        assert_eq!(d.crossfeed, (s.crossfeed, s.crossfeed));
        assert_eq!(d.damping_hz, s.delay_damping_hz);
        assert_eq!(d.flavour, s.flavour);
        assert_eq!(d.character, s.character);
        assert_eq!(d.character_in_loop, s.character_in_loop);
        assert_eq!(d.tap_spread, s.tap_spread);
        assert_eq!(d.mod_depth_ms, s.mod_depth_ms);
        assert_eq!(d.mod_rate_hz, s.mod_rate_hz);
        assert_eq!(d.mod_shape_axis, s.mod_shape_axis);
        assert_eq!(d.mod_skew, s.mod_skew);
        assert_eq!(d.mod_stereo_phase_turns, s.mod_stereo_phase_turns);

        // The grid rather than the axes, so this compares what both ends actually apply.
        // Only the first tap is in use, and only its spacing and gain are live: the pan the
        // spine hands out is inert while Spread is zero, which it is here.
        let spined = d.with_tap_spine(s.taps, s.tap_spacing, s.tap_decay_db);
        assert_eq!(spined.tap_count, s.taps, "one tap");
        assert_eq!(
            spined.taps[0].spacing, 0.0,
            "at the tap that was always there"
        );
        assert_eq!(spined.taps[0].gain, 1.0, "at unity");
    }

    /// Applying this is applying the instrument's own delay block.
    ///
    /// The claim that makes one implementation worth having: whatever a setting means to
    /// `Settings::apply_to`, it means the same here. Compared by what the two delays *do*
    /// rather than by reading settings back off them — most of them have no accessor, and a
    /// setter that silently stopped being called is exactly what this is for.
    #[test]
    fn a_setting_lands_where_the_instruments_own_block_puts_it() {
        let sr = 48_000.0;
        let settings = crate::Settings {
            delay_ms: (123.0, 231.0),
            delay_offset: (0.25, 0.5),
            feedback: (0.4, 0.6),
            crossfeed: 0.3,
            delay_damping_hz: 6_000.0,
            flavour: Flavour::Analog,
            character: 0.7,
            character_in_loop: false,
            taps: 3,
            tap_spacing: 0.8,
            tap_decay_db: 2.0,
            tap_spread: 0.4,
            mod_depth_ms: 1.5,
            mod_rate_hz: 2.0,
            mod_skew: 0.3,
            mod_stereo_phase_turns: 0.125,
            ..crate::Settings::base()
        };

        let mut engine = crate::Engine::new(sr, 512, 4.0, 0.2);
        settings.apply_to(&mut engine);

        let mut mine = StereoDelay::new(sr, 4.0);
        DelaySetting {
            time_ms: settings.delay_ms,
            offset: settings.delay_offset,
            feedback: settings.feedback,
            crossfeed: (settings.crossfeed, settings.crossfeed),
            damping_hz: settings.delay_damping_hz,
            flavour: settings.flavour,
            character: settings.character,
            character_in_loop: settings.character_in_loop,
            tap_spread: settings.tap_spread,
            mod_depth_ms: settings.mod_depth_ms,
            mod_rate_hz: settings.mod_rate_hz,
            mod_shape_axis: settings.mod_shape_axis,
            mod_skew: settings.mod_skew,
            mod_stereo_phase_turns: settings.mod_stereo_phase_turns,
            ..DelaySetting::default()
        }
        .with_tap_spine(settings.taps, settings.tap_spacing, settings.tap_decay_db)
        .apply_to(&mut mine);

        // An impulse and then silence, long enough for several repeats to come round.
        let n = (sr * 1.5) as usize;
        let mut input = vec![0.0; n];
        input[0] = 1.0;
        let run = |delay: &mut StereoDelay| {
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            delay.process(&input, &input, &mut l, &mut r);
            (l, r)
        };

        let (ml, mr) = run(&mut mine);
        let (tl, tr) = run(engine.delay_mut());

        let worst = ml
            .iter()
            .zip(&tl)
            .chain(mr.iter().zip(&tr))
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert_eq!(worst, 0.0, "the two delays differ by {worst}");
    }

    /// The layout the spine cannot describe, which is why the grid is here.
    ///
    /// Circular Delays, from #51's recipe: the loop is the whole cluster, the earlier
    /// arrivals are negative spacings on the same line, and the three are panned right,
    /// left and centre with the first trimmed 3 dB. Checked as a layout rather than as a
    /// sound — `--bin taps` owns the measured train — but a spine cannot even be asked for
    /// this, and that is the claim.
    #[test]
    fn the_grid_reaches_a_layout_no_spine_can_lay_out() {
        let third = 1.0 / 3.0;
        let mut taps = [Tap::default(); MAX_TAPS];
        taps[0] = Tap {
            spacing: 0.0,
            gain: 1.0,
            pan: 0.0,
            ..Tap::default()
        };
        taps[1] = Tap {
            spacing: -2.0 * third,
            gain: crate::util::db_to_lin(-3.0),
            pan: 1.0,
            ..Tap::default()
        };
        taps[2] = Tap {
            spacing: -third,
            gain: 1.0,
            pan: -1.0,
            ..Tap::default()
        };

        let grid = DelaySetting {
            time_ms: (876.0, 876.0),
            feedback: (0.5, 0.5),
            taps,
            tap_count: 3,
            tap_spread: 1.0,
            ..DelaySetting::default()
        };

        // No arrangement of the spine's three axes gives three taps at these pans with one
        // of them trimmed: its gains fall monotonically from unity and its pans are a
        // fixed alternation. Asking it for the same count and spacing shows the gap.
        let spined = DelaySetting::default().with_tap_spine(3, -third, 3.0);
        assert_ne!(
            spined.taps[..3],
            grid.taps[..3],
            "the spine reached the layout, so the grid buys nothing"
        );

        let pans: Vec<f32> = grid.taps[..3].iter().map(|t| t.pan).collect();
        assert_eq!(pans, vec![0.0, 1.0, -1.0], "centre, right, left");

        let mut sr = StereoDelay::new(48_000.0, 4.0);
        grid.apply_to(&mut sr);
        assert_eq!(sr.tap_count(), 3);
    }
}
