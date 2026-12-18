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
//! **What a preset does not say** is anything only a control surface needs: which range a
//! time was typed into, whether a side was linked, which division a synced time came
//! from. The plugin keeps those (see its `parameter_space`), because two settings that
//! resolve to the same figures are the same sound however they were reached. The two
//! monitoring controls — the mutes — are exempt for a different reason, which that module
//! gives.

use crate::controls::character::Flavour;
use crate::controls::delay::DelaySetting;
use crate::instrument::engine::Levels;
use crate::instrument::settings::{Channels, DuckSettings, GateSettings};
use crate::util::db_to_lin;
use crate::{LfoShape, Settings, Topology};

/// A preset's permanent identity, separate from the name shown on screen.
///
/// The name is display text and may be reworded; this is what other crates key off, so a
/// rewording cannot quietly change which controls a preset arrives with. `dsp-plugins`
/// matches on it **exhaustively** to decide the range, divisions and link flags a resolved
/// [`Settings`] cannot carry (`README.md`), which is the point: adding a preset here stops that
/// crate compiling until somebody says what it should look like. The same mapping was once
/// a match on `name` with a `_` arm, where a rename dropped a preset to the default surface
/// with no failure of any kind (ADR-0053).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetId {
    Ambience,
    Room,
    Chamber,
    Plate,
    Hall,
    Cathedral,
    Cloud,
    Undertow,
    Glassworks,
    Driftwood,
    Nebula,
    EventHorizon,
    Keyhole,
    Cascade,
    GravityWell,
    Shatter,
    BreathingRoom,
    TapeCathedral,
    GatedPlate,
    Threshold,
    Carousel,
    Lilt,
    Pressure,
}
/// A named point in the space, with the sentence that says what it is for.
#[derive(Clone, Debug)]
pub struct Preset {
    pub id: PresetId,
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
/// it.
pub fn reverb() -> Vec<Preset> {
    vec![
        Preset {
            id: PresetId::Ambience,
            name: "Ambience",
            note: "Short and bright. Space without a tail.",
            settings: Settings {
                decay_secs: 0.3,
                density: 0.55,
                levels: Levels {
                    input_to_delay: 1.0,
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
            id: PresetId::Room,
            name: "Room",
            note: "Small, neutral, unobtrusive.",
            settings: Settings {
                decay_secs: 0.8,
                density: 0.68,
                levels: Levels {
                    input_to_delay: 1.0,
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
            id: PresetId::Chamber,
            name: "Chamber",
            note: "Denser and longer than a room.",
            settings: Settings {
                decay_secs: 1.5,
                density: 0.8,
                levels: Levels {
                    input_to_delay: 1.0,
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
            id: PresetId::Plate,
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
            id: PresetId::Hall,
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
            id: PresetId::Cathedral,
            name: "Cathedral",
            note: "As large and dark as it goes, with a longer bottom end.",
            settings: Settings {
                decay_secs: 6.0,
                density: 0.95,
                levels: Levels {
                    input_to_delay: 1.0,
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
            id: PresetId::Cloud,
            name: "Cloud",
            note: "Cathedral held far longer: a slow, wide, drifting wash.",
            settings: Settings {
                decay_secs: 14.0,
                late_mod_rate: 0.25,
                levels: Levels {
                    input_to_delay: 1.0,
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
            id: PresetId::Undertow,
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
                    input_to_delay: 1.0,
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
            id: PresetId::Glassworks,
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
                    input_to_delay: 1.0,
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
            id: PresetId::Driftwood,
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
                    input_to_delay: 1.0,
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
            id: PresetId::Nebula,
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
                    input_to_delay: 1.0,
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
        // ---- The Lab's own: the delay feeds the reverb ----
        //
        // Every preset above leaves `send` at zero, so the two stages run beside each
        // other and the reverb hears the dry signal. These are the series path, which is
        // the arrangement only the Lab exposes: what the reverb hears is what the delay
        // already made of the input, so each repeat arrives as its own excitation and the
        // tail is built out of them rather than out of one attack.
        // The Eventide Blackhole reading, which is a space that could not exist rather
        // than a large one: the size and the density at their ends, the longest sweep on
        // the lines the range allows, and a top end that stays up long after a hall's has
        // gone. Cloud and Nebula are the other two washes at this length and both sum the
        // input; this one does not, which is the whole reason it is here.
        Preset {
            id: PresetId::EventHorizon,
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
                    input_to_delay: 1.0,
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
            id: PresetId::Keyhole,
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
            id: PresetId::GatedPlate,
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

/// One delay setting on A, with B left as it opens, which is silent at its default level.
fn one(a: DelaySetting) -> [DelaySetting; 2] {
    [a, DelaySetting::default()]
}

/// The Lab's own: the series path, a delay into a reverb, which no other panel has.
pub fn lab() -> Vec<Preset> {
    vec![
        Preset {
            id: PresetId::Cascade,
            name: "Cascade",
            note: "Each repeat blooms into its own tail. The reverb hears the delay and \
                   nothing else, so the wash arrives in steps rather than all at once.",
            settings: Settings {
                decay_secs: 4.0,
                density: 0.85,
                early: one(DelaySetting {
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
            id: PresetId::GravityWell,
            name: "Gravity Well",
            note: "Repeats fall inward. High feedback into a tail whose injection point \
                   crawls, so each pass enters the network somewhere the last one did not.",
            settings: Settings {
                decay_secs: 7.0,
                density: 0.9,
                dist_depth: 1.0,
                dist_rate: 0.05,
                early: one(DelaySetting {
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
            id: PresetId::Shatter,
            name: "Shatter",
            note: "Short bright repeats into a tail that will not sit still. The line \
                   lengths move fast and lopsided, which is what makes it ring rather \
                   than wash.",
            settings: Settings {
                decay_secs: 3.0,
                density: 0.95,
                early: one(DelaySetting {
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
            id: PresetId::BreathingRoom,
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
                early: one(DelaySetting {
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
            id: PresetId::TapeCathedral,
            name: "Tape Cathedral",
            note: "Tape repeats into the biggest tail here. The delay darkens and wows \
                   before the reverb hears it, so the wash inherits a flutter the network \
                   never put there.",
            settings: Settings {
                decay_secs: 12.0,
                density: 0.93,
                early: one(DelaySetting {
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
            id: PresetId::Threshold,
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
            id: PresetId::Carousel,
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
            id: PresetId::Lilt,
            name: "Lilt",
            note: "One time on both sides with the right pickup late, so the pair shuffles \
                   instead of marching. The sweep over it rises faster than it falls, \
                   leaning the same way the offset does.",
            settings: Settings {
                decay_secs: 2.4,
                density: 0.8,
                early: one(DelaySetting {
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
                    ..Levels::default()
                },
                post_lp_hz: 8000.0,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::Pressure,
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
                    input_to_delay: 1.0,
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
    ]
}

#[cfg(test)]
mod tests {

    /// No reverb preset uses the stereo delay.
    ///
    /// True of every one, and worth holding: it is what lets a Reverb front end carry no
    /// delay controls at all rather than carrying them set to zero (ADR-0053). The Lab's
    /// own go the other way, every one of them running both halves, which is what the
    /// series path is for and why the two lists are two functions.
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

    /// Every identity appears in the table exactly once.
    ///
    /// Two presets sharing an id would both take the first one's surface in
    /// `dsp-plugins`, and an id in the enum that no preset uses is a surface arm nothing
    /// reaches. The exhaustive match there cannot catch either, because both are about this
    /// table rather than about the enum: it checks that every id is *handled*, not that
    /// every id is *used once*.
    #[test]
    fn every_identity_is_spent_exactly_once() {
        const EVERY_ID: [PresetId; 23] = [
            PresetId::Ambience,
            PresetId::Room,
            PresetId::Chamber,
            PresetId::Plate,
            PresetId::Hall,
            PresetId::Cathedral,
            PresetId::Cloud,
            PresetId::Undertow,
            PresetId::Glassworks,
            PresetId::Driftwood,
            PresetId::Nebula,
            PresetId::EventHorizon,
            PresetId::Keyhole,
            PresetId::Cascade,
            PresetId::GravityWell,
            PresetId::Shatter,
            PresetId::BreathingRoom,
            PresetId::TapeCathedral,
            PresetId::GatedPlate,
            PresetId::Threshold,
            PresetId::Carousel,
            PresetId::Lilt,
            PresetId::Pressure,
        ];

        let presets = all();
        assert_eq!(presets.len(), EVERY_ID.len(), "presets against identities");
        for id in EVERY_ID {
            let held = presets.iter().filter(|p| p.id == id).count();
            assert_eq!(held, 1, "{id:?} is used {held} times, not once");
        }
    }
    use super::*;
    use crate::fdn::mixer::MAX_LINES;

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
        // Every preset is audible from one half or the other, which is the only thing the
        // levels can be asked.
        for p in all() {
            let levels = p.settings.levels;
            assert!(
                levels.delay_level > 0.0 || levels.late_level > 0.0,
                "{}: nothing is audible",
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
