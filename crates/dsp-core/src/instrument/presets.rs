//! Human-readable starting points for the two front ends this chain backs.
//!
//! The parameter space is continuous and largely unnamed, which is the point of the
//! design but makes it hard to explore: the interesting sounds are regions, and nothing
//! tells you where they are. These are coordinates with names on them.
//!
//! They live here rather than in the plugin because a preset is a description of the
//! instrument, not of a control surface, and because a description that cannot be
//! measured is how two notes came to quote mixing times that reproduce under no method
//! available (`README.md`). `dsp-measure --bin presets` plays every one of these through
//! the engine the plugin plays.
//!
//! **Two lists, [`reverb`] and [`lab`], and a preset is in one of them.** Ownership is the
//! function rather than a tag read at the panel, because a tag was a property of the sound
//! and reading it to decide which panel offers a preset asked it to carry a second meaning
//! (ADR-0053). The eleven front ends that are chains over components carry their own tables
//! of figures, written in the controls they draw, so a delay or modulation sound is theirs
//! and not here; `dsp-plugins/src/front/README.md` is where each one went.
//!
//! Each literal is [`Settings::base`] plus what it overrides, so the source stays short
//! while the result stays complete. The reverb presets sit on the coordinates of the
//! measured landmarks in [`crate::instrument::regions`], so "Hall" here and Hall there are the same
//! place; their decay times come from each region's `suggested_t60`, which the region
//! metric deliberately excludes, since decay is independent of where you are on the
//! spine.
//!
//! **Each carries its own make-up**, as an output gain in decibels, so that the mixed
//! output gives back the level arriving and a list can be auditioned without reaching for
//! the fader between entries. The figures are measured rather than chosen, `--bin presets`
//! is the column, and `README.md` is why a wet return cannot supply them.
//!
//! **What a preset does not say** is anything only a control surface needs, such as which
//! division a synced time came from, because two settings that resolve to the same figures
//! are the same sound however they were reached. A preset writes back as typed times with
//! sync off. The two monitoring controls, the mutes, are exempt for a different reason,
//! which the plugin's preset module gives.

use crate::controls::character::Flavour;
use crate::controls::delay::DelaySetting;
use crate::instrument::engine::Levels;
use crate::instrument::settings::{Channels, DuckSettings, GateSettings};
use crate::util::db_to_lin;
use crate::{LfoShape, PitchSetting, Settings, Tap, Topology, TremoloSetting, MAX_TAPS};

/// A named point in the space, with the sentence that says what it is for.
#[derive(Clone, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub settings: Settings,
}

/// Both lists in one, in the order a catalogue is played in.
///
/// `--bin presets` and `dsp-measure`'s `preset` lookup want every named setting this
/// chain can be put into, whichever panel offers it. A front end wants its own.
pub fn all() -> Vec<Preset> {
    let mut every = reverb();
    every.extend(lab());
    every
}

/// The Reverb front end's presets: what the network does with nothing in front of it.
///
/// Ownership is this function rather than a tag read at the panel. A tag was a property
/// of the *sound*, so reading it to decide which panel offers a preset asked it to carry a
/// second meaning, and adding a preset then settled its owner by whichever word fitted
/// (ADR-0053). Here a preset is in one list or the other, and there is nowhere else to put
/// it. Which plugins *offer* it is a separate question, answered in `dsp-plugins` by what
/// each plays the same (ADR-0077).
pub fn reverb() -> Vec<Preset> {
    vec![
        Preset {
            name: "Ambience",
            note: "Short and bright. Space without a tail.",
            settings: Settings {
                decay_secs: 0.3,
                density: 0.55,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.22,
                    output_gain: db_to_lin(2.0),
                    ..Levels::default()
                },
                predelay_ms: 8.0,
                size: 0.6,
                tone: 0.7,
                ..Settings::base()
            },
        },
        Preset {
            name: "Room",
            note: "Small, neutral, unobtrusive.",
            settings: Settings {
                decay_secs: 0.8,
                density: 0.68,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.25,
                    output_gain: db_to_lin(2.2),
                    ..Levels::default()
                },
                predelay_ms: 12.0,
                size: 0.8,
                ..Settings::base()
            },
        },
        Preset {
            name: "Chamber",
            note: "Denser and longer than a room.",
            settings: Settings {
                decay_secs: 1.5,
                density: 0.8,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.34,
                    output_gain: db_to_lin(3.1),
                    ..Levels::default()
                },
                post_hp_hz: 70.0,
                post_lp_hz: 8000.0,
                predelay_ms: 18.0,
                size: 1.1,
                tone: 0.4,
                ..Settings::base()
            },
        },
        Preset {
            name: "Plate",
            note: "Very dense, small, bright. The quickest of these to become noise.",
            settings: Settings {
                decay_secs: 2.2,
                levels: Levels {
                    output_gain: db_to_lin(2.4),
                    ..Settings::base().levels
                },
                density: 0.97,
                post_hp_hz: 80.0,
                predelay_ms: 4.0,
                size: 0.7,
                tone: 0.8,
                ..Settings::base()
            },
        },
        Preset {
            name: "Rich Plate",
            note: "The plate held longer, with a slow chorus on the line lengths so the sheet \
                   shimmers rather than rings.",
            settings: Settings {
                decay_secs: 2.8,
                late_mod_depth: 0.8,
                late_mod_rate: 0.7,
                levels: Levels {
                    output_gain: db_to_lin(2.4),
                    ..Settings::base().levels
                },
                density: 0.97,
                post_hp_hz: 80.0,
                predelay_ms: 8.0,
                size: 0.75,
                tone: 0.75,
                ..Settings::base()
            },
        },
        Preset {
            name: "Hall",
            note: "Large and darker. Slower to mix than the plate.",
            settings: Settings {
                decay_secs: 2.6,
                levels: Levels {
                    output_gain: db_to_lin(2.7),
                    ..Settings::base().levels
                },
                density: 0.85,
                post_hp_hz: 90.0,
                post_lp_hz: 6000.0,
                predelay_ms: 28.0,
                size: 1.6,
                tone: 0.25,
                ..Settings::base()
            },
        },
        Preset {
            name: "Cathedral",
            note: "As large and dark as it goes, with a longer bottom end.",
            settings: Settings {
                decay_secs: 6.0,
                density: 0.95,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.35,
                    output_gain: db_to_lin(3.5),
                    ..Levels::default()
                },
                post_hp_hz: 100.0,
                post_lp_hz: 2200.0,
                predelay_ms: 40.0,
                size: 2.0,
                tone: 0.17,
                ..Settings::base()
            },
        },
        Preset {
            name: "Cloud",
            note: "Cathedral held far longer: a slow, wide, drifting wash.",
            settings: Settings {
                decay_secs: 14.0,
                late_mod_rate: 0.25,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.5,
                    output_gain: db_to_lin(3.8),
                    ..Levels::default()
                },
                post_hp_hz: 110.0,
                post_lp_hz: 3500.0,
                predelay_ms: 60.0,
                size: 2.0,
                tone: 0.35,
                ..Settings::base()
            },
        },
        // The four below are what the three modulators are for. Each moves one of them
        // hard enough to be the preset's character rather than a sweetener on it, which
        // is the only way a control this subtle gets heard: the Reverb's own measurements
        // say the injection pattern and the matrix do almost nothing held still.
        Preset {
            name: "Undertow",
            note: "A long dark tail whose source will not hold still: the input crawls \
                   around the network, so the wash swells and recedes without the decay \
                   ever changing.",
            settings: Settings {
                decay_secs: 9.0,
                density: 0.92,
                dist_depth: 1.0,
                dist_rate: 0.07,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.45,
                    output_gain: db_to_lin(3.9),
                    ..Levels::default()
                },
                post_hp_hz: 120.0,
                post_lp_hz: 2800.0,
                predelay_ms: 45.0,
                size: 1.9,
                tone: 0.2,
                ..Settings::base()
            },
        },
        Preset {
            name: "Glassworks",
            note: "Bright and hard-edged, with a quick asymmetric sweep on the line \
                   lengths. The rise and fall happen at different rates, which is the \
                   part no plain waveform does.",
            settings: Settings {
                decay_secs: 4.0,
                density: 0.88,
                late_mod_depth: 0.9,
                late_mod_rate: 1.9,
                late_mod_shape: 0.45,
                late_mod_skew: 0.65,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.38,
                    output_gain: db_to_lin(2.5),
                    ..Levels::default()
                },
                post_hp_hz: 220.0,
                post_lp_hz: 16000.0,
                predelay_ms: 12.0,
                size: 0.8,
                tone: 0.8,
                ..Settings::base()
            },
        },
        Preset {
            name: "Driftwood",
            note: "The sweep has no beat to lock onto: enough jitter on its rate that the \
                   wobble never repeats, and enough bias that the lines sit long more \
                   often than short. Tape that was never quite rewound straight.",
            settings: Settings {
                decay_secs: 5.5,
                density: 0.8,
                late_mod_bias: -0.45,
                late_mod_depth: 2.4,
                late_mod_jitter: 0.75,
                late_mod_rate: 0.45,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.42,
                    output_gain: db_to_lin(3.2),
                    ..Levels::default()
                },
                post_hp_hz: 150.0,
                post_lp_hz: 5200.0,
                predelay_ms: 20.0,
                size: 1.3,
                tone: 0.4,
                ..Settings::base()
            },
        },
        Preset {
            name: "Nebula",
            note: "Every modulator at once and all of them slow: the lines, the matrix and \
                   the injection point each on their own cycle, none of them in step. The \
                   longest tail here, and the least still.",
            settings: Settings {
                decay_secs: 18.0,
                density: 0.97,
                dist_depth: 0.7,
                dist_rate: 0.13,
                late_mod_depth: 1.6,
                late_mod_rate: 0.19,
                matrix_depth: 0.6,
                matrix_rate: 0.06,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.55,
                    output_gain: db_to_lin(3.1),
                    ..Levels::default()
                },
                post_hp_hz: 100.0,
                post_lp_hz: 4200.0,
                predelay_ms: 70.0,
                size: 2.0,
                tone: 0.3,
                ..Settings::base()
            },
        },
        // A space that could not exist rather than a large one: the size and the density
        // at their ends, the longest sweep on the lines the range allows, and a top end
        // that stays up long after a hall's has gone. Cloud and Nebula are the other two
        // washes at this length and both sum the input; this one does not, which is the
        // whole reason it is here.
        Preset {
            name: "Event Horizon",
            note: "The input falls in as it arrived, two sides and never summed, so a \
                   stereo source keeps its own picture all the way down. Bright for \
                   something this large, and never quite still.",
            settings: Settings {
                // The one preset in the list that does not collapse what it is given. A
                // mono source still spreads, the network making the field as it does for
                // every other entry; a stereo one arrives as two sides and stays that way.
                channels: Channels::StereoToStereo,
                decay_secs: 16.0,
                density: 1.0,
                late_mod_depth: 2.2,
                late_mod_rate: 0.09,
                matrix_depth: 0.45,
                matrix_rate: 0.04,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.6,
                    output_gain: db_to_lin(1.7),
                    ..Levels::default()
                },
                post_hp_hz: 60.0,
                post_lp_hz: 12000.0,
                predelay_ms: 100.0,
                size: 2.0,
                tone: 0.6,
                ..Settings::base()
            },
        },
        Preset {
            name: "Keyhole",
            note: "A room with its sides brought together. The picture collapses before \
                   the output does, so a fold to mono costs nothing and the tail cannot \
                   thin out against the dry.",
            settings: Settings {
                // Both, in this order, and the order is the point. Width at zero puts every
                // line at the same pan, so the two sides carry one signal and summing them
                // is exact; collapsing a wide tail sums two decorrelated signals, which
                // reads quiet by as much as the picture was wide.
                channels: Channels::MonoToMono,
                decay_secs: 1.1,
                density: 0.9,
                levels: Levels {
                    output_gain: db_to_lin(2.7),
                    ..Settings::base().levels
                },
                post_hp_hz: 180.0,
                post_lp_hz: 9000.0,
                predelay_ms: 8.0,
                size: 0.6,
                tone: 0.55,
                width: 0.0,
                ..Settings::base()
            },
        },
        // The gate's own, and a tail and a gate with nothing in front: no delay time, no
        // feed, no early level. It is the hard end of the one knob that is gate and
        // expander both, and `Threshold` is the soft end on the Lab, so each panel that
        // draws the group has a patch that moves all six of it.
        Preset {
            name: "Gated Plate",
            note: "A plate that does not end, it stops. The gate sits across the wet \
                   output and holds open about as long as a small room would, then shuts \
                   on the whole tail at once.",
            settings: Settings {
                decay_secs: 1.9,
                density: 0.97,
                gate: GateSettings {
                    threshold_db: -30.0,
                    range_db: 60.0,
                    // The hard end of the one knob that is gate and expander both, because
                    // what this imitates is a gate and nothing softer sounds like one.
                    ratio: 20.0,
                    attack_ms: 0.3,
                    hold_ms: 160.0,
                    release_ms: 35.0,
                },
                levels: Levels {
                    mix: 0.45,
                    output_gain: db_to_lin(3.4),
                    ..Settings::base().levels
                },
                post_hp_hz: 200.0,
                post_lp_hz: 14000.0,
                predelay_ms: 6.0,
                size: 0.85,
                tone: 0.72,
                ..Settings::base()
            },
        },
    ]
}

/// A dual delay, its left line and its right, as the two tap engines play it.
///
/// A takes the left side's time, offset and feedback on one tap hard left, and B the right
/// side's hard right. Everything else is the setting's one value, the medium and the sweep
/// included, which is what lets one medium and one sweep on the panel say it. The right
/// side read the sweep `mod_stereo_phase_turns` round from the left, so B's tap reads its
/// own oscillator there and the two engines run with no stereo phase of their own.
///
/// A tap at full Spread places both input channels where its pan says, so a hard-panned
/// tap is the one line it replaces twice over for a source summed to mono. That is why a
/// preset built on this hears each engine at [`SIDE_LEVEL`]: the pair is then the dual
/// delay it was, sample for sample, in time, offset, feedback, damping and medium.
///
/// One thing does not survive the move exactly: a sweep with a stereo phase, which tape's
/// wow is as well as the sweep itself. A tap's phase moves where the tap *reads* the sweep
/// while the loop sweeps at the base phase, so B's repeats circulate in step with A's
/// where the right line's loop ran a quarter turn ahead. The quarter turn is kept on B's
/// tap, which keeps the width of what is heard; the presets that sweep were measured
/// again (`README.md`).
fn sides(d: DelaySetting) -> [DelaySetting; 2] {
    // B's tap reads the sweep a quarter turn on only where there is a sweep to read. At
    // no depth it stays at the default, so a panel shows no offset on modulation that is
    // not there.
    let swept = d.mod_depth_ms != 0.0;
    let side = |time: f32, offset: f32, feedback: f32, pan: f32, phase: f32| {
        let mut taps = d.taps;
        taps[0] = Tap {
            pan,
            phase_turns: phase,
            ..Tap::default()
        };
        DelaySetting {
            time_ms: (time, time),
            offset: (offset, offset),
            feedback: (feedback, feedback),
            crossfeed: (0.0, 0.0),
            taps,
            tap_count: 1,
            tap_spread: 1.0,
            mod_stereo_phase_turns: 0.0,
            ..d
        }
    };
    [
        side(d.time_ms.0, d.offset.0, d.feedback.0, -1.0, 0.0),
        side(
            d.time_ms.1,
            d.offset.1,
            d.feedback.1,
            1.0,
            if swept { d.mod_stereo_phase_turns } else { 0.0 },
        ),
    ]
}

/// How loud each engine is heard in a preset built on [`sides`]: half, because each carries
/// both input channels to its one side.
const SIDE_LEVEL: f32 = 0.5;

/// The Lab's own: the delay and the reverb together, in series or side by side, and the two
/// inserts wherever the matrix puts them, which no other panel has.
pub fn lab() -> Vec<Preset> {
    vec![
        Preset {
            name: "Cascade",
            note: "Each repeat blooms into its own tail. The reverb hears only the \
                   delay, so the wash arrives in steps rather than all at once.",
            settings: Settings {
                decay_secs: 4.0,
                density: 0.85,
                early: sides(DelaySetting {
                    time_ms: (375.0, 500.0),
                    feedback: (0.45, 0.4),
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.0,
                    send: 1.0,
                    delay_level: 0.55,
                    late_level: 0.8,
                    mix: 0.45,
                    output_gain: db_to_lin(4.0),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    ..Levels::default()
                },
                post_lp_hz: 7000.0,
                predelay_ms: 20.0,
                size: 1.3,
                tone: 0.45,
                ..Settings::base()
            },
        },
        Preset {
            name: "Gravity Well",
            note: "Repeats fall inward. High feedback into a tail whose injection point \
                   crawls, so each pass enters the network somewhere the last one did not.",
            settings: Settings {
                decay_secs: 7.0,
                density: 0.9,
                dist_depth: 1.0,
                dist_rate: 0.05,
                early: sides(DelaySetting {
                    time_ms: (640.0, 820.0),
                    feedback: (0.72, 0.68),
                    damping_hz: 4500.0,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.0,
                    send: 0.9,
                    delay_level: 0.4,
                    late_level: 1.0,
                    mix: 0.55,
                    output_gain: db_to_lin(4.8),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    ..Levels::default()
                },
                post_hp_hz: 110.0,
                post_lp_hz: 3400.0,
                predelay_ms: 35.0,
                size: 1.8,
                tone: 0.25,
                ..Settings::base()
            },
        },
        Preset {
            name: "Shatter",
            note: "Short bright repeats into a tail that will not sit still. The line \
                   lengths move fast and lopsided, which is what makes it ring rather \
                   than wash.",
            settings: Settings {
                decay_secs: 3.0,
                density: 0.95,
                early: sides(DelaySetting {
                    time_ms: (90.0, 140.0),
                    feedback: (0.55, 0.5),
                    flavour: Flavour::Digital,
                    character: 0.3,
                    ..DelaySetting::default()
                }),
                late_mod_depth: 1.4,
                late_mod_rate: 2.6,
                late_mod_shape: 0.5,
                late_mod_skew: 0.75,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.0,
                    send: 1.0,
                    delay_level: 0.35,
                    late_level: 0.9,
                    mix: 0.4,
                    output_gain: db_to_lin(3.2),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    ..Levels::default()
                },
                post_hp_hz: 260.0,
                post_lp_hz: 15000.0,
                predelay_ms: 8.0,
                size: 0.7,
                tone: 0.8,
                ..Settings::base()
            },
        },
        Preset {
            name: "Breathing Room",
            note: "A wash that waits. Heavily ducked, so it is gone while you play and \
                   swells into every gap you leave it.",
            settings: Settings {
                decay_secs: 6.0,
                density: 0.88,
                duck: DuckSettings {
                    amount_db: 14.0,
                    threshold_db: -34.0,
                    release_ms: 420.0,
                    swell: 0.7,
                },
                early: sides(DelaySetting {
                    time_ms: (280.0, 420.0),
                    feedback: (0.35, 0.3),
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.6,
                    send: 0.8,
                    delay_level: 0.5,
                    late_level: 1.0,
                    mix: 0.6,
                    output_gain: db_to_lin(3.9),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    ..Levels::default()
                },
                post_hp_hz: 140.0,
                post_lp_hz: 6000.0,
                predelay_ms: 30.0,
                size: 1.5,
                tone: 0.4,
                ..Settings::base()
            },
        },
        Preset {
            name: "Tape Cathedral",
            note: "Tape repeats into the biggest tail here. The delay darkens and wows \
                   before the reverb hears it, so the wash inherits a flutter the network \
                   never put there.",
            settings: Settings {
                decay_secs: 12.0,
                density: 0.93,
                early: sides(DelaySetting {
                    time_ms: (500.0, 750.0),
                    feedback: (0.6, 0.58),
                    damping_hz: 3800.0,
                    flavour: Flavour::Tape,
                    character: 0.6,
                    character_in_loop: true,
                    mod_depth_ms: 3.0,
                    mod_rate_hz: 0.4,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.0,
                    send: 1.0,
                    delay_level: 0.45,
                    late_level: 1.0,
                    mix: 0.5,
                    output_gain: db_to_lin(4.1),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    ..Levels::default()
                },
                post_hp_hz: 100.0,
                post_lp_hz: 4000.0,
                predelay_ms: 60.0,
                size: 2.0,
                tone: 0.3,
                ..Settings::base()
            },
        },
        // Below are the Lab's demonstrators: each makes one control that nothing else in
        // the list moves into the whole character of a sound, which is the only way a
        // player finds a control that no preset ever touches.
        Preset {
            name: "Threshold",
            note: "A tail only for what you played hard. The gate is soft enough here to \
                   be an expander rather than a gate, so a quiet note keeps a thinned wet \
                   and a hard one blooms behind it.",
            settings: Settings {
                decay_secs: 3.0,
                density: 0.9,
                gate: GateSettings {
                    threshold_db: -24.0,
                    range_db: 26.0,
                    // The soft end of the same knob. A low ratio thins a quiet tail
                    // rather than removing it, which is the half of the control the gated
                    // plate above cannot show.
                    ratio: 3.5,
                    attack_ms: 2.5,
                    hold_ms: 45.0,
                    release_ms: 260.0,
                },
                levels: Levels {
                    mix: 0.4,
                    output_gain: db_to_lin(3.0),
                    ..Settings::base().levels
                },
                post_hp_hz: 120.0,
                predelay_ms: 18.0,
                size: 1.1,
                ..Settings::base()
            },
        },
        Preset {
            name: "Carousel",
            note: "Energy goes round rather than out. It enters at one stop and the mixing \
                   has travelled only part of the way round the circle, so arrivals walk \
                   the field in order and come back where they started.",
            settings: Settings {
                decay_secs: 5.0,
                density: 0.45,
                late_input_focus: 1.0,
                levels: Levels {
                    mix: 0.42,
                    output_gain: db_to_lin(2.3),
                    ..Settings::base().levels
                },
                // Eight stops rather than sixteen: a lap a listener can follow needs
                // arrivals far enough apart to count, and the line count under a ring is
                // how many there are rather than a ceiling (`settings.rs`).
                lines: 8,
                post_hp_hz: 90.0,
                predelay_ms: 25.0,
                ring_amount: 0.55,
                tone: 0.45,
                topology: Topology::PingPong,
                ..Settings::base()
            },
        },
        Preset {
            name: "Lilt",
            note: "One time on both sides with the right pickup late, so the pair shuffles \
                   instead of marching. The sweep over it rises faster than it falls, \
                   leaning the same way the offset does.",
            settings: Settings {
                decay_secs: 2.4,
                density: 0.8,
                early: sides(DelaySetting {
                    time_ms: (300.0, 300.0),
                    offset: (0.0, 0.34),
                    feedback: (0.52, 0.48),
                    character: 0.5,
                    mod_depth_ms: 1.8,
                    mod_rate_hz: 0.4,
                    // Toward the triangle, and rising faster than it falls: the sweep leans
                    // the same way the offset does instead of sitting symmetrically across
                    // it.
                    mod_shape: LfoShape::nearest(-0.7),
                    mod_shape_axis: -0.7,
                    mod_skew: 0.55,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.0,
                    send: 0.6,
                    delay_level: 0.7,
                    late_level: 0.7,
                    mix: 0.4,
                    output_gain: db_to_lin(3.6),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    ..Levels::default()
                },
                post_lp_hz: 8000.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Pressure",
            note: "The dry is held back and the wash is driven into the ceiling, so the \
                   limiter is part of the sound rather than a guard on it. The tail leans \
                   on whatever you play and lets go when you stop.",
            settings: Settings {
                // Low enough that the wash reaches it. Every other preset leaves the
                // ceiling where it catches a true-peak overshoot and is never otherwise
                // heard; here it is the effect, so the make-up this preset carries holds
                // at the level it was measured at and not above it (`README.md`).
                ceiling_db: -7.0,
                decay_secs: 5.0,
                density: 0.95,
                levels: Levels {
                    input_to_delay: 0.0,
                    early_a: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    // The dry's own level, under the blend rather than instead of it: the
                    // wash can be made to dominate without Mix leaving the source behind.
                    input_to_out: 0.55,
                    mix: 0.6,
                    output_gain: db_to_lin(5.3),
                    ..Levels::default()
                },
                post_hp_hz: 80.0,
                post_lp_hz: 6500.0,
                predelay_ms: 30.0,
                size: 1.6,
                tone: 0.35,
                ..Settings::base()
            },
        },
        Preset {
            name: "Concert Hall",
            note: "Four early reflections trading sides and falling away, heard beside the \
                   tail rather than feeding it, and a slow chorus in the wash.",
            settings: Settings {
                decay_secs: 2.8,
                density: 0.85,
                // The hardware's early taps sum at the output beside the tank and never
                // enter it, so the send is zero, the tail is fed from the input, and the
                // taps are placed reads with no loop behind them.
                early: [
                    DelaySetting {
                        time_ms: (23.0, 23.0),
                        taps: concert_hall_reflections(),
                        tap_count: 4,
                        tap_spread: 1.0,
                        mod_stereo_phase_turns: 0.0,
                        damping_hz: 6000.0,
                        ..DelaySetting::default()
                    },
                    DelaySetting::default(),
                ],
                late_mod_depth: 0.6,
                late_mod_rate: 0.5,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    early_a: 1.0,
                    early_b: 0.0,
                    delay_level: 0.45,
                    late_level: 1.0,
                    mix: 0.35,
                    output_gain: db_to_lin(2.5),
                    ..Levels::default()
                },
                post_hp_hz: 90.0,
                post_lp_hz: 7000.0,
                predelay_ms: 28.0,
                size: 1.6,
                tone: 0.3,
                ..Settings::base()
            },
        },
        // Written against recordings of a hardware cloud (`docs/experiments/cloud-reverb/`).
        // The direct feed is held under the whole and the taps bring the rest in behind it,
        // so the level is still rising after the first arrivals. Density sits low on the
        // spine because a slow build-up is the sound: at the top the network is a wash
        // before the taps have landed. The taps are few and quiet because four coherent
        // copies of the source comb what the network is fed, and that reads as ringing.
        Preset {
            name: "Overcast",
            note: "A cloud that gathers. Separate echoes first, still swelling behind the \
                   note, closing over slowly into a wide, dark drift that never settles on \
                   one pitch.",
            settings: Settings {
                decay_secs: 18.3,
                density: 0.305,
                early: [early_feed(86.0, 0.72), early_feed(115.0, 0.69)],
                high_decay: 0.78,
                late_mod_depth: 0.9,
                late_mod_rate: 0.2,
                low_decay: 0.17,
                levels: Levels {
                    input_to_delay: 1.0,
                    early_a: 1.0,
                    early_b: 1.0,
                    input_to_reverb: 0.7,
                    send: 0.25,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.4,
                    output_gain: db_to_lin(3.4),
                    ..Levels::default()
                },
                post_hp_hz: 20.0,
                post_lp_hz: 4000.0,
                predelay_ms: 110.0,
                size: 1.8,
                tone: 0.0,
                width: 1.5,
                ..Settings::base()
            },
        },
        // The four below are what the inserts and the matrix are for, each a routing that
        // the two halves alone cannot say.
        Preset {
            name: "Halo",
            note: "The tail never hears the note. It hears two detuned voices of it, so the \
                   wash is a little out of tune with itself while what you played stays \
                   clean in front of it.",
            settings: Settings {
                decay_secs: 7.0,
                density: 0.93,
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 0.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.45,
                    output_gain: db_to_lin(4.4),
                    input_to_pitch: 1.0,
                    pitch_to_reverb: 1.0,
                    early_a: 0.0,
                    ..Levels::default()
                },
                pitch: PitchSetting {
                    cents: [-14.0, 11.0],
                    delay_ms: [22.0, 31.0],
                    level: [1.0, 0.8],
                    pan: [-0.7, 0.7],
                    mod_depth: 5.0,
                    mod_rate_hz: 0.17,
                    mod_shape: 0.3,
                    mod_skew: 0.3,
                    mod_bias: 0.2,
                    mod_jitter: 0.35,
                },
                post_hp_hz: 160.0,
                post_lp_hz: 9000.0,
                predelay_ms: 35.0,
                size: 1.7,
                tone: 0.5,
                ..Settings::base()
            },
        },
        Preset {
            name: "Lighthouse",
            note: "The tail turns. Its low half and its high half swell in opposition and \
                   its two sides a quarter turn apart, so a held chord goes round the room \
                   about every three seconds.",
            settings: Settings {
                decay_secs: 8.0,
                density: 0.92,
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    // A little of the tail around the tremolo, so the dark side of the turn
                    // is a tail further off rather than a hole.
                    late_level: 0.2,
                    mix: 0.5,
                    output_gain: db_to_lin(4.8),
                    late_to_trem: 1.0,
                    trem_level: 1.0,
                    early_a: 0.0,
                    ..Levels::default()
                },
                tremolo: TremoloSetting {
                    rate_hz: 0.33,
                    depth: 1.0,
                    skew: 0.3,
                    stereo_turns: 0.25,
                    band_turns: 0.5,
                    crossover_hz: 650.0,
                    ..TremoloSetting::default()
                },
                post_hp_hz: 110.0,
                post_lp_hz: 8000.0,
                predelay_ms: 30.0,
                size: 1.8,
                tone: 0.5,
                ..Settings::base()
            },
        },
        Preset {
            name: "Motel",
            note: "An amplifier with its tremolo on, in a small room. The note reaches you \
                   only through the cycle, with two voices a few cents off it for \
                   thickness, and the room behind holds still.",
            settings: Settings {
                decay_secs: 0.9,
                density: 0.75,
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 0.3,
                    // Wholly wet, which is what makes the dry's one way out the tremolo.
                    mix: 1.0,
                    output_gain: db_to_lin(3.2),
                    input_to_pitch: 1.0,
                    pitch_to_trem: 0.45,
                    input_to_trem: 1.0,
                    trem_level: 1.0,
                    early_a: 0.0,
                    input_to_out: 0.0,
                    ..Levels::default()
                },
                pitch: PitchSetting {
                    cents: [-5.0, 5.0],
                    delay_ms: [9.0, 14.0],
                    pan: [-0.5, 0.5],
                    ..PitchSetting::default()
                },
                tremolo: TremoloSetting {
                    rate_hz: 5.2,
                    depth: 0.7,
                    // Toward the triangle and mostly open, as a bias-wobble stage is, with
                    // enough jitter that it is a circuit and not a clock.
                    shape: -0.35,
                    bias: 0.2,
                    jitter: 0.08,
                    ..TremoloSetting::default()
                },
                post_hp_hz: 80.0,
                post_lp_hz: 9000.0,
                predelay_ms: 6.0,
                size: 0.7,
                tone: 0.55,
                ..Settings::base()
            },
        },
        Preset {
            name: "Loom",
            note: "Two grids of four taps, one in straight time and one in threes, each \
                   throwing some of its repeats into the other. Two detuned voices thread \
                   through the repeats, and a square tremolo cuts the weave.",
            settings: Settings {
                decay_secs: 3.2,
                density: 0.88,
                delay_input_focus: 0.5,
                early: loom(),
                levels: Levels {
                    input_to_delay: 0.75,
                    input_to_reverb: 0.0,
                    send: 0.35,
                    early_a: 0.8,
                    early_b: 0.65,
                    delay_level: 0.35,
                    late_level: 0.6,
                    mix: 0.45,
                    output_gain: db_to_lin(2.8),
                    input_to_pitch: 1.0,
                    pitch_to_delay: 0.6,
                    pitch_level: 0.25,
                    delay_to_trem: 0.8,
                    trem_level: 1.0,
                    ..Levels::default()
                },
                pitch: PitchSetting {
                    cents: [-8.0, 12.0],
                    delay_ms: [12.0, 19.0],
                    level: [0.9, 0.9],
                    pan: [-0.8, 0.8],
                    ..PitchSetting::default()
                },
                tremolo: TremoloSetting {
                    // Four to one of engine A's 480 ms.
                    rate_hz: 8.33,
                    depth: 0.6,
                    shape: 0.7,
                    stereo_turns: 0.5,
                    ..TremoloSetting::default()
                },
                post_hp_hz: 130.0,
                post_lp_hz: 9000.0,
                predelay_ms: 15.0,
                size: 1.2,
                tone: 0.55,
                ..Settings::base()
            },
        },
        // Below, one each for the pairs and triples of the four modules that nothing
        // above uses on its own, so every combination has somewhere to start
        // (`every_combination_of_modules_has_a_preset`). Those without the reverb leave
        // its settings at base, since nothing of it is heard.
        Preset {
            name: "Doubletrack",
            note: "A second take behind the first. The note is detuned a little either way \
                   before it reaches the delay, so each side's slap is a slightly different \
                   performance rather than an echo of this one.",
            settings: Settings {
                early: sides(DelaySetting {
                    time_ms: (95.0, 130.0),
                    feedback: (0.15, 0.15),
                    damping_hz: 6000.0,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.4,
                    output_gain: db_to_lin(3.9),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    input_to_pitch: 1.0,
                    pitch_to_delay: 1.0,
                    ..Levels::default()
                },
                pitch: PitchSetting {
                    cents: [-7.0, 7.0],
                    ..PitchSetting::default()
                },
                post_hp_hz: 90.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Pulse Train",
            note: "The repeats stutter and the note does not. Only the delay goes through \
                   the tremolo, a near-square chop with its sides in opposition, so the \
                   echoes flicker left and right behind a steady dry.",
            settings: Settings {
                early: sides(DelaySetting {
                    time_ms: (375.0, 500.0),
                    feedback: (0.4, 0.38),
                    damping_hz: 5000.0,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.0,
                    delay_level: 0.0,
                    late_level: 0.0,
                    mix: 0.4,
                    output_gain: db_to_lin(3.6),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    delay_to_trem: 1.0,
                    trem_level: 1.0,
                    ..Levels::default()
                },
                tremolo: TremoloSetting {
                    rate_hz: 6.0,
                    depth: 0.9,
                    shape: 0.8,
                    stereo_turns: 0.5,
                    ..TremoloSetting::default()
                },
                post_hp_hz: 90.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Rotor",
            note: "A turning speaker, roughly. Two voices drift in pitch while the tremolo \
                   moves their low and high halves against each other and around the \
                   sides, and the dry stays as it was.",
            settings: Settings {
                levels: Levels {
                    input_to_reverb: 0.0,
                    late_level: 0.0,
                    mix: 0.5,
                    output_gain: db_to_lin(5.0),
                    early_a: 0.0,
                    input_to_pitch: 1.0,
                    pitch_to_trem: 1.0,
                    trem_level: 1.0,
                    ..Settings::base().levels
                },
                pitch: PitchSetting {
                    cents: [-6.0, 6.0],
                    delay_ms: [4.0, 7.0],
                    mod_depth: 6.0,
                    mod_rate_hz: 0.8,
                    ..PitchSetting::default()
                },
                tremolo: TremoloSetting {
                    rate_hz: 0.8,
                    depth: 0.5,
                    stereo_turns: 0.25,
                    band_turns: 0.5,
                    ..TremoloSetting::default()
                },
                post_hp_hz: 70.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Mirage",
            note: "Echoes that are slightly wrong. Only the detuned voices reach the delay \
                   and the delay is all the tail hears, so the repeats and the wash behind \
                   them both sit a few cents either side of what you played.",
            settings: Settings {
                decay_secs: 5.0,
                density: 0.9,
                early: sides(DelaySetting {
                    time_ms: (420.0, 560.0),
                    feedback: (0.35, 0.35),
                    damping_hz: 4500.0,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 0.0,
                    send: 0.8,
                    delay_level: 0.5,
                    late_level: 0.8,
                    mix: 0.45,
                    output_gain: db_to_lin(4.7),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    input_to_pitch: 1.0,
                    pitch_to_delay: 1.0,
                    ..Levels::default()
                },
                pitch: PitchSetting {
                    cents: [-12.0, 10.0],
                    delay_ms: [15.0, 25.0],
                    pan: [-0.8, 0.8],
                    ..PitchSetting::default()
                },
                post_hp_hz: 120.0,
                post_lp_hz: 8000.0,
                size: 1.5,
                tone: 0.45,
                ..Settings::base()
            },
        },
        Preset {
            name: "Harbour",
            note: "Repeats over a tail that rises and falls like water against a wall. The \
                   delay and the reverb hear the note side by side, and only the tail goes \
                   through the slow tremolo, so the echoes hold steady over a moving wash.",
            settings: Settings {
                decay_secs: 4.5,
                density: 0.88,
                early: sides(DelaySetting {
                    time_ms: (300.0, 450.0),
                    feedback: (0.3, 0.3),
                    damping_hz: 4000.0,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    delay_level: 0.5,
                    late_level: 0.2,
                    mix: 0.45,
                    output_gain: db_to_lin(2.9),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    late_to_trem: 1.0,
                    trem_level: 1.0,
                    ..Levels::default()
                },
                tremolo: TremoloSetting {
                    rate_hz: 0.25,
                    depth: 0.8,
                    stereo_turns: 0.25,
                    ..TremoloSetting::default()
                },
                post_hp_hz: 110.0,
                post_lp_hz: 8500.0,
                size: 1.4,
                tone: 0.5,
                ..Settings::base()
            },
        },
        Preset {
            name: "Shortwave",
            note: "A signal through weather. Voices pulled off pitch and wandering feed a \
                   dark delay, and a fast, uneven tremolo flutters the repeats as if the \
                   station were drifting.",
            settings: Settings {
                early: sides(DelaySetting {
                    time_ms: (160.0, 240.0),
                    feedback: (0.5, 0.5),
                    damping_hz: 3000.0,
                    ..DelaySetting::default()
                }),
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 0.0,
                    delay_level: 0.0,
                    late_level: 0.0,
                    mix: 0.45,
                    output_gain: db_to_lin(4.9),
                    early_a: SIDE_LEVEL,
                    early_b: SIDE_LEVEL,
                    input_to_pitch: 1.0,
                    pitch_to_delay: 1.0,
                    delay_to_trem: 1.0,
                    trem_level: 1.0,
                    ..Levels::default()
                },
                pitch: PitchSetting {
                    cents: [-18.0, 15.0],
                    mod_depth: 8.0,
                    mod_rate_hz: 3.5,
                    mod_jitter: 0.5,
                    ..PitchSetting::default()
                },
                tremolo: TremoloSetting {
                    rate_hz: 11.0,
                    depth: 0.5,
                    shape: -0.2,
                    jitter: 0.4,
                    ..TremoloSetting::default()
                },
                post_hp_hz: 250.0,
                post_lp_hz: 5000.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Jungle 2",
            note: "A rack unit's other starting point: the clean repeat of the Mono Delay's \
                   Jungle 1 at a longer time, with a bright plate under the note and its \
                   repeats, the two halves even with the dry.",
            settings: Settings {
                // The Reverb's Plate, so the plate here is the one a player already knows.
                decay_secs: 2.2,
                density: 0.97,
                predelay_ms: 4.0,
                size: 0.7,
                tone: 0.8,
                post_hp_hz: 80.0,
                // One clean line at a fixed time with a barely moving read, on engine A
                // alone. The sweep is two hundredths of what the panel allows at this time.
                early: [
                    DelaySetting {
                        time_ms: (425.0, 425.0),
                        feedback: (0.3, 0.3),
                        damping_hz: 10_000.0,
                        mod_depth_ms: 1.2,
                        mod_rate_hz: 0.6,
                        mod_stereo_phase_turns: 0.0,
                        ..DelaySetting::default()
                    },
                    DelaySetting::default(),
                ],
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.5,
                    early_a: 1.0,
                    early_b: 0.0,
                    delay_level: 1.0,
                    late_level: 0.7,
                    mix: 0.5,
                    output_gain: db_to_lin(1.8),
                    ..Levels::default()
                },
                ..Settings::base()
            },
        },
    ]
}

/// Loom's two grids: engine A in quarters of 480 ms and engine B in thirds of 720, with a
/// fourth tap on its half.
///
/// Every tap sends some of itself round its own loop and some into the other's, which is
/// one budget (`Tap::cross`), so eight taps recirculating decay as one line would.
fn loom() -> [DelaySetting; 2] {
    let tap = |at: f32, gain: f32, pan: f32, send: f32, cross: f32, depth: f32, phase: f32| Tap {
        spacing: at - 1.0,
        gain,
        pan,
        send,
        cross,
        depth_scale: depth,
        phase_turns: phase,
    };
    let line = |time: f32, feedback: f32, damping_hz: f32, taps: [Tap; MAX_TAPS]| DelaySetting {
        time_ms: (time, time),
        feedback: (feedback, feedback),
        damping_hz,
        diffusion: 0.3,
        flavour: Flavour::Analog,
        character: 0.35,
        taps,
        tap_count: MAX_TAPS,
        tap_spread: 1.0,
        // One sweep across both, as the panel has one.
        mod_depth_ms: 1.5,
        mod_rate_hz: 0.6,
        mod_bias: 0.25,
        mod_jitter: 0.2,
        mod_stereo_phase_turns: 0.0,
        ..DelaySetting::default()
    };
    [
        line(
            480.0,
            0.45,
            6_000.0,
            [
                tap(0.25, 0.9, -0.8, 0.2, 0.1, 0.4, 0.125),
                tap(0.5, 0.6, 0.3, 0.3, 0.2, 0.6, 0.25),
                tap(0.75, 0.75, -0.3, 0.2, 0.3, 0.8, 0.5),
                tap(1.0, 0.5, 0.8, 0.5, 0.2, 0.9, 0.75),
            ],
        ),
        line(
            720.0,
            0.4,
            4_500.0,
            [
                tap(1.0 / 3.0, 0.8, 0.9, 0.2, 0.2, 0.5, 0.5),
                tap(0.5, 0.35, 0.0, 0.1, 0.3, 0.7, 0.625),
                tap(2.0 / 3.0, 0.65, -0.9, 0.3, 0.2, 0.8, 0.75),
                tap(1.0, 0.5, 0.4, 0.4, 0.3, 0.9, 0.875),
            ],
        ),
    ]
}

/// A pair of taps for the network rather than the ear, one at `time_ms` and one `spacing`
/// of that later, with no loop behind them.
fn early_feed(time_ms: f32, spacing: f32) -> DelaySetting {
    let mut taps = [Tap::default(); MAX_TAPS];
    taps[1].spacing = spacing;
    DelaySetting {
        time_ms: (time_ms, time_ms),
        taps,
        tap_count: 2,
        mod_stereo_phase_turns: 0.0,
        ..DelaySetting::default()
    }
}

/// Concert Hall's reflections at 23, 31, 47 and 61 ms, as multiples of the first past it,
/// each later one quieter and on the other side of the one before.
fn concert_hall_reflections() -> [Tap; MAX_TAPS] {
    let tap = |at_ms: f32, gain: f32, pan: f32| Tap {
        spacing: at_ms / 23.0 - 1.0,
        gain,
        pan,
        ..Tap::default()
    };
    [
        tap(23.0, 1.0, -1.0),
        tap(31.0, 0.85, 1.0),
        tap(47.0, 0.7, -0.6),
        tap(61.0, 0.55, 0.6),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::tone::{HIGH_DECAY_RANGE, LOW_DECAY_RANGE};
    use crate::fdn::mixer::MAX_LINES;
    use crate::Stage;

    /// A dual delay split by [`sides`] is the dual delay, sample for sample, in everything
    /// the two engines can state apart.
    ///
    /// The Lab's presets were written for one stereo delay with a time a side, and the panel
    /// is two tap engines with one time each. Time, offset, feedback, damping and the medium
    /// a side are what the move has to keep, and it keeps them exactly. The sweep it does not
    /// when it has a stereo phase, and [`sides`] says why, so the stereo phase is zero here.
    #[test]
    fn a_dual_delay_split_into_sides_is_the_same_delay() {
        let dual = DelaySetting {
            time_ms: (375.0, 500.0),
            offset: (0.0, 0.2),
            feedback: (0.45, 0.4),
            damping_hz: 4_500.0,
            flavour: Flavour::Tape,
            character: 0.6,
            mod_depth_ms: 3.0,
            mod_rate_hz: 0.4,
            mod_stereo_phase_turns: 0.0,
            ..DelaySetting::default()
        };
        let render = |early: [DelaySetting; 2], early_a: f32, early_b: f32| {
            let settings = Settings {
                early,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 0.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 1.0,
                    early_a,
                    early_b,
                    ..Levels::default()
                },
                ..Settings::base()
            };
            let mut engine = crate::Engine::new(48_000.0, 256, 2.0, 0.5);
            let routing = settings.apply_to(&mut engine);
            let n = 48_000 * 2;
            let mut input = vec![0.0f32; n];
            input[0] = 0.5;
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            for (k, chunk) in input.chunks(256).enumerate() {
                let at = k * 256;
                let m = chunk.len();
                engine.process(
                    &routing,
                    chunk,
                    chunk,
                    &mut l[at..at + m],
                    &mut r[at..at + m],
                );
            }
            (l, r)
        };

        let (ol, or) = render([dual, DelaySetting::default()], 1.0, 0.0);
        let (sl, sr) = render(sides(dual), SIDE_LEVEL, SIDE_LEVEL);
        let worst = ol
            .iter()
            .zip(&sl)
            .chain(or.iter().zip(&sr))
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        let peak = ol.iter().chain(&or).fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(
            peak > 1e-3,
            "the dual delay was silent, so this compared nothing"
        );
        assert!(
            worst <= 1e-6 * peak.max(1.0),
            "the split differs from the dual delay by {worst} against a peak of {peak}"
        );
    }

    /// No reverb preset uses the stereo delay.
    ///
    /// True of every one, and worth holding: it is what lets a Reverb front end carry no
    /// delay controls at all rather than carrying them set to zero (ADR-0053). The Lab's
    /// own go the other way, reaching for the delay and the inserts as well as the tail, which
    /// is what the Lab is for and why the two lists are two functions.
    #[test]
    fn no_reverb_preset_reaches_for_the_delay() {
        for p in reverb() {
            assert_eq!(
                p.settings.levels.delay_level, 0.0,
                "{} is a reverb preset but leaves the delay audible",
                p.name
            );
        }
    }

    /// No preset routes signal anywhere it is not heard.
    ///
    /// A feed that is up and not on a path from the input to the output changes no sample,
    /// and on the Lab's grid it still reads as routing: a player looking for why a stage
    /// sounds the way it does finds a feed into it and nothing coming out. The engine
    /// levels balance the two delays inside the early stage, so with that stage out of
    /// circuit they are down too, and the whole of its column reads as off.
    #[test]
    fn no_preset_routes_signal_where_it_is_not_heard() {
        let mut wrong = Vec::new();
        for p in all() {
            let levels = &p.settings.levels;
            for from in Stage::ALL {
                for to in Stage::ALL {
                    let level = levels.feed(from, to).unwrap_or(0.0);
                    if level != 0.0 && !levels.live_feed(from, to) {
                        wrong.push(format!(
                            "{}: {} -> {} is {level:.2} and carries nothing to the output",
                            p.name,
                            from.name(),
                            to.name()
                        ));
                    }
                }
            }
            if !levels.stage_live(Stage::Early) {
                for (engine, level) in [("A", levels.early_a), ("B", levels.early_b)] {
                    if level != 0.0 {
                        wrong.push(format!(
                            "{}: Engine {engine} is {level:.2} with Early out of circuit",
                            p.name
                        ));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    /// Every combination of two or more of the four modules is some Lab preset's sound.
    ///
    /// The Lab's whole claim is that the modules combine, and a pairing no preset uses is
    /// one a player meets only by building it from the grid. A preset counts for the set
    /// of stages it has in circuit, exactly, so the routing rule above is what makes this
    /// reading honest.
    #[test]
    fn every_combination_of_modules_has_a_preset() {
        const MODULES: [(Stage, &str); 4] = [
            (Stage::Early, "delay"),
            (Stage::Late, "reverb"),
            (Stage::Pitch, "pitch"),
            (Stage::Trem, "tremolo"),
        ];
        let used: Vec<u8> = lab()
            .iter()
            .map(|p| {
                (0..MODULES.len())
                    .filter(|&k| p.settings.levels.stage_live(MODULES[k].0))
                    .fold(0u8, |set, k| set | 1 << k)
            })
            .collect();
        let missing: Vec<String> = (0u8..1 << MODULES.len())
            .filter(|set| set.count_ones() >= 2 && !used.contains(set))
            .map(|set| {
                (0..MODULES.len())
                    .filter(|k| set & 1 << k != 0)
                    .map(|k| MODULES[k].1)
                    .collect::<Vec<_>>()
                    .join("+")
            })
            .collect();
        assert!(
            missing.is_empty(),
            "no Lab preset uses {}",
            missing.join(", ")
        );
    }

    /// No preset shapes a modulator that moves nothing.
    ///
    /// An LFO at no depth has no target, so its rate and shape change no sample, and a
    /// panel showing them set reads as modulation that is not there. With the depth at
    /// zero every other control of that oscillator stays at its default.
    #[test]
    fn no_preset_shapes_a_modulator_at_no_depth() {
        let base = Settings::base();
        let delay = DelaySetting::default();
        let pitch = PitchSetting::default();
        let trem = TremoloSetting::default();
        let mut wrong = Vec::new();
        for p in all() {
            let s = &p.settings;
            let mut quiet = |lfo: &str, depth: f32, rest: &[(&str, f32, f32)]| {
                if depth != 0.0 {
                    return;
                }
                for (field, got, default) in rest {
                    if got != default {
                        wrong.push(format!(
                            "{}: {lfo} is at no depth with {field} {got} (default {default})",
                            p.name
                        ));
                    }
                }
            };
            #[rustfmt::skip]
            quiet("the line sweep", s.late_mod_depth, &[
                ("rate", s.late_mod_rate, base.late_mod_rate),
                ("shape", s.late_mod_shape, base.late_mod_shape),
                ("skew", s.late_mod_skew, base.late_mod_skew),
                ("bias", s.late_mod_bias, base.late_mod_bias),
                ("jitter", s.late_mod_jitter, base.late_mod_jitter),
            ]);
            #[rustfmt::skip]
            quiet("the matrix sweep", s.matrix_depth, &[
                ("rate", s.matrix_rate, base.matrix_rate),
                ("shape", s.matrix_shape, base.matrix_shape),
                ("skew", s.matrix_skew, base.matrix_skew),
                ("bias", s.matrix_bias, base.matrix_bias),
                ("jitter", s.matrix_jitter, base.matrix_jitter),
            ]);
            #[rustfmt::skip]
            quiet("the distribution sweep", s.dist_depth, &[
                ("rate", s.dist_rate, base.dist_rate),
                ("shape", s.dist_shape, base.dist_shape),
                ("skew", s.dist_skew, base.dist_skew),
                ("bias", s.dist_bias, base.dist_bias),
                ("jitter", s.dist_jitter, base.dist_jitter),
            ]);
            for (engine, d) in ["Engine A's sweep", "Engine B's sweep"]
                .iter()
                .zip(&s.early)
            {
                let shape_moved = f32::from(u8::from(d.mod_shape != delay.mod_shape));
                #[rustfmt::skip]
                quiet(engine, d.mod_depth_ms, &[
                    ("rate", d.mod_rate_hz, delay.mod_rate_hz),
                    ("shape", d.mod_shape_axis, delay.mod_shape_axis),
                    ("waveform", shape_moved, 0.0),
                    ("skew", d.mod_skew, delay.mod_skew),
                    ("bias", d.mod_bias, delay.mod_bias),
                    ("jitter", d.mod_jitter, delay.mod_jitter),
                ]);
                // Not the sweep-wide stereo phase: the Lab's tap engines pin it at zero and
                // carry the offset on the taps, so zero is where it rests there. A tap's
                // phase is where that tap reads the sweep, and the panel draws it.
                let tap_phases: Vec<(String, f32, f32)> = (d.taps.iter().take(d.tap_count))
                    .enumerate()
                    .map(|(k, t)| (format!("tap {} phase", k + 1), t.phase_turns, 0.0))
                    .collect();
                let tap_phases: Vec<(&str, f32, f32)> = tap_phases
                    .iter()
                    .map(|(f, got, default)| (f.as_str(), *got, *default))
                    .collect();
                quiet(engine, d.mod_depth_ms, &tap_phases);
            }
            let (pi, tr) = (&s.pitch, &s.tremolo);
            #[rustfmt::skip]
            quiet("the pitch sweep", pi.mod_depth, &[
                ("rate", pi.mod_rate_hz, pitch.mod_rate_hz),
                ("shape", pi.mod_shape, pitch.mod_shape),
                ("skew", pi.mod_skew, pitch.mod_skew),
                ("bias", pi.mod_bias, pitch.mod_bias),
                ("jitter", pi.mod_jitter, pitch.mod_jitter),
            ]);
            #[rustfmt::skip]
            quiet("the tremolo", tr.depth, &[
                ("rate", tr.rate_hz, trem.rate_hz),
                ("shape", tr.shape, trem.shape),
                ("skew", tr.skew, trem.skew),
                ("bias", tr.bias, trem.bias),
                ("jitter", tr.jitter, trem.jitter),
                ("stereo offset", tr.stereo_turns, trem.stereo_turns),
                ("band offset", tr.band_turns, trem.band_turns),
            ]);
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn every_preset_is_named_described_and_distinct() {
        let all = all();
        assert!(all.len() >= 10, "only {} presets", all.len());
        let mut names: Vec<&str> = all.iter().map(|p| p.name).collect();
        for p in &all {
            assert!(!p.name.is_empty(), "a preset has no name");
            assert!(!p.note.is_empty(), "{} has no description", p.name);
        }
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate preset name");
    }

    #[test]
    fn every_front_end_has_somewhere_to_start() {
        // A panel whose list opens on nothing is a panel with no way in.
        assert!(!reverb().is_empty(), "the Reverb has no presets");
        assert!(!lab().is_empty(), "the Lab has no presets");
        assert_eq!(
            all().len(),
            reverb().len() + lab().len(),
            "a preset is in one list, the other, or neither"
        );
        // Every preset has some stage in circuit, through whichever exit: the tremolo
        // carries the delay's repeats alone in one of them.
        for p in all() {
            let levels = p.settings.levels;
            assert!(
                [Stage::Pitch, Stage::Early, Stage::Late, Stage::Trem]
                    .iter()
                    .any(|&s| levels.stage_live(s)),
                "{}: nothing but the dry is audible",
                p.name
            );
        }
    }

    #[test]
    fn no_preset_asks_the_engine_for_something_it_cannot_do() {
        // The engine clamps rather than complaining, so an illegal setting is not a crash
        // but a preset that sounds like something nobody chose. The feedback bound is the
        // one that matters most: at or above unity a delay does not decay.
        for p in all() {
            let s = &p.settings;
            let n = p.name;
            assert!(
                s.lines >= 1 && s.lines <= MAX_LINES,
                "{n}: {} lines",
                s.lines
            );
            for d in &s.early {
                assert!(d.time_ms.0 > 0.0 && d.time_ms.1 > 0.0, "{n}: zero delay");
                assert!(
                    d.feedback.0.abs() < 1.0 && d.feedback.1.abs() < 1.0,
                    "{n}: feedback {:?} does not decay",
                    d.feedback
                );
            }
            assert!(s.decay_secs > 0.0, "{n}: no decay");
            assert!(s.size > 0.0, "{n}: zero size");
            assert!(
                (0.0..=1.0).contains(&s.density),
                "{n}: density {}",
                s.density
            );
            assert!((0.0..=1.0).contains(&s.tone), "{n}: tone {}", s.tone);
            assert!((0.0..=2.0).contains(&s.width), "{n}: width {}", s.width);
            for (trim, (min, max)) in [
                (s.low_decay, LOW_DECAY_RANGE),
                (s.high_decay, HIGH_DECAY_RANGE),
            ] {
                assert!((min..=max).contains(&trim), "{n}: decay trim {trim}");
            }
            assert!(
                s.post_hp_hz < s.post_lp_hz,
                "{n}: the post filters cross at {} / {}",
                s.post_hp_hz,
                s.post_lp_hz
            );
            assert!(
                s.predelay_ms >= 0.0 && s.predelay_ms <= 500.0,
                "{n}: predelay {} ms",
                s.predelay_ms
            );
        }
    }

    #[test]
    fn a_preset_can_be_played_without_touching_a_parameter() {
        // A preset is a config, so applying one and running audio
        // through it needs nothing from the plugin crate.
        let mut engine = crate::Engine::new(48_000.0, 64, 2.0, 0.5);
        for p in all() {
            let routing = p.settings.apply_to(&mut engine);
            engine.clear();
            let mut left = vec![0.0f32; 64];
            let mut right = vec![0.0f32; 64];
            left[0] = 1.0;
            engine.process_in_place(&routing, &mut left, &mut right);
            let out: f32 = left.iter().chain(right.iter()).map(|s| s.abs()).sum();
            assert!(out.is_finite() && out > 0.0, "{} is silent", p.name);
        }
    }
}
