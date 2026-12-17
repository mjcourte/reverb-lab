//! Human-readable starting points, as resolved settings.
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
use crate::instrument::engine::{GateAt, Levels};
use crate::instrument::settings::{Channels, DuckSettings, GateSettings};
use crate::util::db_to_lin;
use crate::{Settings, Topology};

/// Which kind of effect a preset is, for a list that has to be read rather than scrolled.
///
/// Not a property of the engine, which has one structure and one continuum: Slapback and
/// Cathedral are the same machine at different settings (ADR-0028). It is a property of
/// the *sound*, and the reason it lives beside the presets is that the alternative is
/// every caller re-deriving it from levels and delay times, which is a guess.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Discrete repeats you can count.
    Delay,
    /// Short, swept, and heard as movement rather than as echoes.
    Modulation,
    /// A tail.
    Reverb,
    /// Both stages at once, with the delay feeding the reverb. Only the Lab has the
    /// routing these are written in, so only the Lab offers them.
    Lab,
}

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
    Micropitch,
    BucketBrigade,
    LoFiDigital,
    Slapback,
    PingPongDelay,
    DualMonoDelay,
    TapeEcho,
    DottedEighthSync,
    DualDigital,
    CircularDelays,
    Symphonic,
    Chorus,
    TriStereo,
    /// The four push-buttons of a Roland SDD-320, which are four fixed depth-and-rate
    /// pairs rather than four algorithms.
    DimensionOne,
    DimensionTwo,
    DimensionThree,
    DimensionFour,
    Flange,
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
    pub family: Family,
    pub settings: Settings,
}

/// Every preset, grouped loosely from delay to reverb.
/// One of the SDD-320's four buttons.
///
/// A constructor rather than four written-out tables, because the four differ in exactly
/// two numbers: writing the other dozen settings out four times would only invite them to
/// drift apart, and the hardware's buttons really do select a depth-and-rate pair and
/// nothing else.
///
/// `mod_stereo_phase_turns` at a half turn is what makes this a Dimension rather than a
/// chorus. The two sides sweep in opposition, so width comes from the sides disagreeing
/// about *when* rather than about how long, and no voice is pitch-shifted on its own.
fn dimension(
    id: PresetId,
    name: &'static str,
    note: &'static str,
    mod_depth_ms: f32,
    mod_rate_hz: f32,
) -> Preset {
    Preset {
        id,
        name,
        family: Family::Modulation,
        note,
        settings: Settings {
            // One time on both sides. The stereo is the phase, not the times.
            delay_ms: (12.0, 12.0),
            feedback: (0.0, 0.0),
            // Bucket brigade, lightly: clock-coupled brightness and a little compression
            // are what the box sounds like, and it has no quantisation to model.
            flavour: Flavour::Analog,
            character: 0.25,
            mod_depth_ms,
            mod_rate_hz,
            mod_stereo_phase_turns: 0.5,
            levels: Levels {
                input_to_delay: 1.0,
                input_to_reverb: 0.0,
                send: 0.0,
                delay_level: 1.0,
                late_level: 0.0,
                mix: 0.5,
                output_gain: db_to_lin(3.1),
                ..Levels::default()
            },
            ..Settings::base()
        },
    }
}

pub fn all() -> Vec<Preset> {
    vec![
        Preset {
            id: PresetId::Micropitch,
            name: "Micropitch",
            family: Family::Modulation,
            note: "Nine cents apart, short delays, no reverb. Width from disagreement.",
            settings: Settings {
                delay_damping_hz: 14000.0,
                delay_ms: (12.0, 18.0),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.45,
                    output_gain: db_to_lin(3.5),
                    ..Levels::default()
                },
                micropitch_mix: 1.0,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::BucketBrigade,
            name: "Bucket Brigade",
            family: Family::Delay,
            note: "Analog BBD. Brightness follows the delay time, as the clock does.",
            settings: Settings {
                character: 0.85,
                decay_secs: 1.1,
                delay_damping_hz: 9000.0,
                delay_ms: (320.0, 320.0),
                feedback: (0.55, 0.55),
                flavour: Flavour::Analog,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.18,
                    mix: 0.35,
                    output_gain: db_to_lin(2.6),
                    ..Levels::default()
                },
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::LoFiDigital,
            name: "Lo-Fi Digital",
            family: Family::Delay,
            note: "8-bit in the loop. The grain accumulates as the repeats decay.",
            settings: Settings {
                character: 0.8,
                delay_damping_hz: 12000.0,
                delay_ms: (250.0, 250.0),
                feedback: (0.6, 0.6),
                flavour: Flavour::Digital,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.4,
                    output_gain: db_to_lin(2.4),
                    ..Levels::default()
                },
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::Slapback,
            name: "Slapback",
            family: Family::Delay,
            note: "One short repeat, both sides together. No reverb at all.",
            settings: Settings {
                character: 0.25,
                delay_damping_hz: 6000.0,
                delay_ms: (115.0, 115.0),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.34,
                    output_gain: db_to_lin(2.6),
                    ..Levels::default()
                },
                lines: 4,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::PingPongDelay,
            name: "Ping Pong Delay",
            family: Family::Delay,
            note: "Input to one side, full cross-feed: repeats alternate.",
            settings: Settings {
                crossfeed: 1.0,
                delay_damping_hz: 6000.0,
                delay_input_focus: 1.0,
                delay_ms: (300.0, 300.0),
                feedback: (0.55, 0.55),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.35,
                    output_gain: db_to_lin(3.0),
                    ..Levels::default()
                },
                lines: 4,
                topology: Topology::PingPong,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::DualMonoDelay,
            name: "Dual Mono Delay",
            family: Family::Delay,
            note: "Tempo-locked 1/4 and 1/8D, matched tails, sides never mix.",
            settings: Settings {
                channels: Channels::DualMono,
                delay_ms: (500.0, 375.0),
                feedback: (0.6, 0.682),
                group_separation: 1.0,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.45,
                    mix: 0.32,
                    output_gain: db_to_lin(2.1),
                    ..Levels::default()
                },
                topology: Topology::Rings { groups: 2 },
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::TapeEcho,
            name: "Tape Echo",
            family: Family::Delay,
            note: "Darker repeats with a little wobble.",
            settings: Settings {
                character: 0.6,
                decay_secs: 1.2,
                delay_damping_hz: 3200.0,
                delay_ms: (280.0, 280.0),
                density: 0.5,
                feedback: (0.62, 0.62),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.25,
                    delay_level: 1.0,
                    late_level: 0.12,
                    mix: 0.34,
                    output_gain: db_to_lin(2.5),
                    ..Levels::default()
                },
                mod_depth_ms: 0.59999996,
                mod_rate_hz: 0.55,
                post_hp_hz: 90.0,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::DottedEighthSync,
            name: "Dotted 8th (sync)",
            family: Family::Delay,
            note: "Tempo-synced dotted eighth, the classic rhythmic delay.",
            settings: Settings {
                decay_secs: 1.4,
                delay_damping_hz: 7000.0,
                delay_ms: (375.0, 375.0),
                feedback: (0.45, 0.45),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.25,
                    mix: 0.3,
                    output_gain: db_to_lin(2.3),
                    ..Levels::default()
                },
                ..Settings::base()
            },
        },
        // Two digital delays side by side, which is the TC2290 way of using one: a long
        // side and a short one at different feedbacks, so the two trains drift apart
        // instead of landing together. Free-running rather than tempo-locked, because
        // 398:798 is not a grid division and that is the point — the near-1:2 ratio puts
        // the short side's repeats between the long side's without ever agreeing.
        //
        // Mono in, because a 2290 in front of one instrument is what this is for: both
        // lines hear the same signal and the image comes from the times rather than from
        // the source being stereo. Dual Mono would be the other reading and would leave
        // the right side silent on a mono source.
        Preset {
            id: PresetId::DualDigital,
            name: "Dual Digital",
            family: Family::Delay,
            note: "Two digital delays at odds: 398 ms against 798, different tails, no mixing.",
            settings: Settings {
                delay_ms: (398.0, 798.0),
                feedback: (0.51, 0.31),
                // The sides must not talk to each other, or the two trains become one
                // train that bounces, which is Ping Pong and already has a preset.
                crossfeed: 0.0,
                delay_damping_hz: 16_000.0,
                mod_depth_ms: 2.5,
                mod_rate_hz: 0.18,
                mod_stereo_phase_turns: 0.25,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.42,
                    output_gain: db_to_lin(2.6),
                    ..Levels::default()
                },
                lines: 4,
                ..Settings::base()
            },
        },
        // The PCM70's Circular Delays. The figure is the lap rather than the first step:
        // the base read is the *end* of the pattern and the taps fill the time before it,
        // so each repeat plays the figure again instead of smearing it
        // (`../primitives/multitap/README.md`). Three
        // arrivals 292 ms apart on an 876 ms loop, hard right, hard left, centre.
        //
        // The even cluster rather than the machine, which puts its third arrival at
        // 888 ms, 3.041 base times and not 3. Measured, and the uneven version
        // needs per-tap times the spine does not have; the even one is the sound and it
        // follows tempo without knowing tempo exists. At 146 BPM the lap is three beats.
        Preset {
            id: PresetId::CircularDelays,
            name: "Circular Delays",
            family: Family::Delay,
            note: "Three arrivals that come round rather than march away. The lap is the figure.",
            settings: Settings {
                delay_ms: (876.0, 876.0),
                feedback: (0.5, 0.5),
                taps: 3,
                tap_spacing: -1.0 / 3.0,
                // Flat: the lap's own 6 dB is the decay, and a tap trim on top of it
                // tilts the figure instead of repeating it.
                tap_decay_db: 0.0,
                // The taps make the image, which is the whole sound: at zero they would
                // all be heard where the input already is.
                tap_spread: 1.0,
                delay_damping_hz: 10_000.0,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.45,
                    output_gain: db_to_lin(-2.6),
                    ..Levels::default()
                },
                lines: 4,
                ..Settings::base()
            },
        },
        // A chorus made of the network rather than of the delay, which is the project's
        // claim pointed at the modulation family: the lines are the voices, their
        // modulation is spread evenly in phase, and at this size they land where a
        // chorus lands. Measured against the Chorus preset: the network reaches
        // the same detune spread with several voices instead of one a side.
        //
        // Decay as short as the control goes, because a chorus has no tail. What is left
        // at 0.08 s is not an exponential at all, which is the difference between this
        // and a very small room.
        Preset {
            id: PresetId::Symphonic,
            name: "Symphonic",
            family: Family::Modulation,
            note: "The network as a chorus: several detuned voices, no tail.",
            settings: Settings {
                // The SPX-90 this is named for ran at about 31.25 kHz with roughly 12 kHz
                // of bandwidth, and the roll-off is half of why its Symphonic program is
                // remembered as warm rather than as a clean chorus. That part is a
                // documented fact about the hardware and costs one setting here.
                //
                // The rest of the unit is not modelled and is not pretended to be: its
                // stereo cross-feed matrix has no counterpart in the delay half this
                // preset does not use, and the scatter matrix is a different structure
                // reaching a similar place rather than the same one.
                post_lp_hz: 12_000.0,
                decay_secs: 0.08,
                density: 0.15,
                size: 0.25,
                lines: 8,
                predelay_ms: 0.0,
                late_mod_depth: 1.5,
                late_mod_rate: 0.8,
                // Nothing from the delay half: the voices are the network's lines, and a
                // repeat in front of them would be an echo rather than a voice.
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.5,
                    output_gain: db_to_lin(4.4),
                    ..Levels::default()
                },
                tone: 0.75,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::Chorus,
            name: "Chorus",
            family: Family::Modulation,
            note: "Short modulated delay, no feedback.",
            settings: Settings {
                delay_ms: (18.0, 24.0),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.5,
                    output_gain: db_to_lin(3.1),
                    ..Levels::default()
                },
                lines: 4,
                mod_depth_ms: 1.5,
                mod_rate_hz: 0.8,
                ..Settings::base()
            },
        },
        // The tri-stereo layout, which turns out to be a topology rather than a feature:
        // four rings at full separation put each group at its own place across the field,
        // and the lines inside a group are the voices there. Scatter cannot do it — with
        // one group there is one centre, so Width spreads the voices by alternation and
        // they land at the edges rather than across.
        //
        // Eight lines rather than four, because a ring per line leaves each group with a
        // single voice and the field collapses back to the edges.
        Preset {
            id: PresetId::TriStereo,
            name: "Tri-Stereo",
            family: Family::Modulation,
            note: "Voices placed across the field, each group sweeping on its own.",
            settings: Settings {
                decay_secs: 0.08,
                density: 0.15,
                size: 0.25,
                lines: 8,
                topology: Topology::Rings { groups: 4 },
                group_separation: 1.0,
                predelay_ms: 0.0,
                late_mod_depth: 1.5,
                late_mod_rate: 0.8,
                levels: Levels {
                    input_to_delay: 0.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.5,
                    output_gain: db_to_lin(4.4),
                    ..Levels::default()
                },
                tone: 0.75,
                ..Settings::base()
            },
        },
        // The four buttons of a Roland SDD-320. One architecture, four fixed
        // depth-and-rate pairs, which is why these are four presets of one shape rather
        // than four algorithms: the hardware's buttons select a pair and nothing else.
        //
        // What makes it a Dimension rather than a chorus is the half-turn stereo phase.
        // The two sides sweep in opposition, so the width comes from the sides
        // disagreeing about *when* rather than about how long, and the dry signal is
        // never pitch-shifted on its own. That is one setting here and it is the whole
        // trick; the rest is a short BBD delay with no feedback.
        //
        // Combination buttons are not here. On the hardware they are extra pairs, not a
        // different structure, so they are four more rows of the same table and are worth
        // adding only if the four single modes turn out to be used.
        dimension(
            PresetId::DimensionOne,
            "Dimension 1",
            "The subtlest of the four: a slow half-turn sweep, barely a chorus.",
            0.35,
            0.35,
        ),
        dimension(
            PresetId::DimensionTwo,
            "Dimension 2",
            "Wider, still slow enough that nothing wobbles.",
            0.65,
            0.55,
        ),
        dimension(
            PresetId::DimensionThree,
            "Dimension 3",
            "The one most records used: obvious width, no audible pitch.",
            1.0,
            0.9,
        ),
        dimension(
            PresetId::DimensionFour,
            "Dimension 4",
            "As far as the buttons go, where the sweep starts to be heard as movement.",
            1.5,
            1.4,
        ),
        Preset {
            id: PresetId::Flange,
            name: "Flange",
            // The network cannot reach a flange: its shortest comb is 13.87 ms against
            // this preset's 3.00, and size is clamped at 0.25 (ADR-0053).
            family: Family::Delay,
            note: "Very short delay, deep sweep, high feedback.",
            settings: Settings {
                delay_ms: (3.0, 3.0),
                feedback: (0.5, 0.5),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.5,
                    output_gain: db_to_lin(2.6),
                    ..Levels::default()
                },
                lines: 4,
                mod_depth_ms: 1.4,
                mod_stereo_phase_turns: 0.0,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::Ambience,
            name: "Ambience",
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
            family: Family::Reverb,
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
        Preset {
            id: PresetId::Cascade,
            name: "Cascade",
            family: Family::Lab,
            note: "Each repeat blooms into its own tail. The reverb hears the delay and \
                   nothing else, so the wash arrives in steps rather than all at once.",
            settings: Settings {
                decay_secs: 4.0,
                delay_ms: (375.0, 500.0),
                density: 0.85,
                feedback: (0.45, 0.4),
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
            family: Family::Lab,
            note: "Repeats fall inward. High feedback into a tail whose injection point \
                   crawls, so each pass enters the network somewhere the last one did not.",
            settings: Settings {
                decay_secs: 7.0,
                delay_ms: (640.0, 820.0),
                density: 0.9,
                dist_depth: 1.0,
                dist_rate: 0.05,
                feedback: (0.72, 0.68),
                delay_damping_hz: 4500.0,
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
            family: Family::Lab,
            note: "Short bright repeats into a tail that will not sit still. The line \
                   lengths move fast and lopsided, which is what makes it ring rather \
                   than wash.",
            settings: Settings {
                character: 0.3,
                decay_secs: 3.0,
                delay_ms: (90.0, 140.0),
                density: 0.95,
                feedback: (0.55, 0.5),
                flavour: Flavour::Digital,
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
            family: Family::Lab,
            note: "A wash that waits. Heavily ducked, so it is gone while you play and \
                   swells into every gap you leave it.",
            settings: Settings {
                decay_secs: 6.0,
                delay_ms: (280.0, 420.0),
                density: 0.88,
                duck: DuckSettings {
                    amount_db: 14.0,
                    threshold_db: -34.0,
                    release_ms: 420.0,
                    swell: 0.7,
                },
                feedback: (0.35, 0.3),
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
            family: Family::Lab,
            note: "Tape repeats into the biggest tail here. The delay darkens and wows \
                   before the reverb hears it, so the wash inherits a flutter the network \
                   never put there.",
            settings: Settings {
                character: 0.6,
                character_in_loop: true,
                decay_secs: 12.0,
                delay_ms: (500.0, 750.0),
                delay_damping_hz: 3800.0,
                density: 0.93,
                feedback: (0.6, 0.58),
                flavour: Flavour::Tape,
                mod_depth_ms: 3.0,
                mod_rate_hz: 0.4,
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
        // The seven below are the Lab's demonstrators: each makes one control that nothing
        // else in the list moves into the whole character of a sound, which is the only way
        // a player finds a control that no preset ever touches.
        Preset {
            id: PresetId::GatedPlate,
            name: "Gated Plate",
            family: Family::Lab,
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
                gate_at: GateAt::WetOutput,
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
        Preset {
            id: PresetId::Threshold,
            name: "Threshold",
            family: Family::Lab,
            note: "Only what you play hard reaches the tail. The expander stands in front \
                   of the effects rather than across their output, so a quiet note stays \
                   dry and a hard one blooms behind it.",
            settings: Settings {
                decay_secs: 3.0,
                density: 0.9,
                gate: GateSettings {
                    threshold_db: -24.0,
                    range_db: 26.0,
                    // The soft end of the same knob. A low ratio is an expander, which is
                    // a dynamic send rather than a gate, and it is the half of the control
                    // the gated plate above cannot show.
                    ratio: 3.5,
                    attack_ms: 2.5,
                    hold_ms: 45.0,
                    release_ms: 260.0,
                },
                gate_at: GateAt::IntoEffects,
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
            family: Family::Lab,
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
            family: Family::Lab,
            note: "One time on both sides with the right pickup late, so the pair shuffles \
                   instead of marching. The sweep over it rises faster than it falls, \
                   leaning the same way the offset does.",
            settings: Settings {
                character: 0.5,
                decay_secs: 2.4,
                delay_ms: (300.0, 300.0),
                delay_offset: (0.0, 0.34),
                density: 0.8,
                feedback: (0.52, 0.48),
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
                mod_depth_ms: 1.8,
                mod_rate_hz: 0.4,
                // Toward the triangle, and rising faster than it falls: the sweep leans the
                // same way the offset does instead of sitting symmetrically across it.
                mod_shape_axis: -0.7,
                mod_skew: 0.55,
                post_lp_hz: 8000.0,
                ..Settings::base()
            },
        },
        Preset {
            id: PresetId::Pressure,
            name: "Pressure",
            family: Family::Lab,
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
    /// delay controls at all rather than carrying them set to zero (ADR-0053). The
    /// converse is **not** true and no test pretends otherwise — four delay presets use a
    /// little of the tail — which is why that record says presets spanning the cut have to
    /// be re-cut rather than re-tagged.
    #[test]
    fn no_reverb_preset_reaches_for_the_delay() {
        for p in all().iter().filter(|p| p.family == Family::Reverb) {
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
        const EVERY_ID: [PresetId; 41] = [
            PresetId::Micropitch,
            PresetId::BucketBrigade,
            PresetId::LoFiDigital,
            PresetId::Slapback,
            PresetId::PingPongDelay,
            PresetId::DualMonoDelay,
            PresetId::TapeEcho,
            PresetId::DottedEighthSync,
            PresetId::DualDigital,
            PresetId::CircularDelays,
            PresetId::Symphonic,
            PresetId::Chorus,
            PresetId::TriStereo,
            PresetId::DimensionOne,
            PresetId::DimensionTwo,
            PresetId::DimensionThree,
            PresetId::DimensionFour,
            PresetId::Flange,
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

    /// One setting, as the name a reader would look for and a reading of its value.
    ///
    /// A written list rather than a derive, because Rust has no reflection and the question
    /// below is about the table in this file rather than about the type. What it costs is a
    /// line per setting; what it buys is that the question can be asked at all.
    macro_rules! probe {
        ($($field:tt).+) => {
            (
                stringify!($($field).+),
                (|s: &Settings| format!("{:?}", s.$($field).+)) as fn(&Settings) -> String,
            )
        };
    }

    /// A setting's name beside a reading of its value, which is what one probe is.
    type Probe = (&'static str, fn(&Settings) -> String);

    /// Every setting, in the order [`Settings`] declares them.
    fn probes() -> Vec<Probe> {
        vec![
            probe!(channels),
            probe!(delay_ms),
            probe!(delay_offset),
            probe!(feedback),
            probe!(crossfeed),
            probe!(delay_damping_hz),
            probe!(character),
            probe!(flavour),
            probe!(character_in_loop),
            probe!(delay_input_focus),
            probe!(taps),
            probe!(tap_spacing),
            probe!(tap_decay_db),
            probe!(tap_spread),
            probe!(mod_depth_ms),
            probe!(mod_rate_hz),
            probe!(mod_shape_axis),
            probe!(mod_skew),
            probe!(mod_stereo_phase_turns),
            probe!(predelay_ms),
            probe!(density),
            probe!(lines),
            probe!(topology),
            probe!(late_input_focus),
            probe!(decay_secs),
            probe!(size),
            probe!(freeze),
            probe!(tone),
            probe!(late_mod_depth),
            probe!(late_mod_rate),
            probe!(matrix_depth),
            probe!(matrix_rate),
            probe!(dist_depth),
            probe!(dist_rate),
            probe!(late_mod_shape),
            probe!(late_mod_skew),
            probe!(late_mod_bias),
            probe!(late_mod_jitter),
            probe!(width),
            probe!(ring_amount),
            probe!(group_separation),
            probe!(tank_amp),
            probe!(tank_drive),
            probe!(micropitch_cents),
            probe!(micropitch_mix),
            probe!(post_hp_hz),
            probe!(post_lp_hz),
            probe!(gate_at),
            probe!(gate.threshold_db),
            probe!(gate.range_db),
            probe!(gate.ratio),
            probe!(gate.attack_ms),
            probe!(gate.hold_ms),
            probe!(gate.release_ms),
            probe!(trem.rate_hz),
            probe!(trem.depth),
            probe!(trem.stereo_phase),
            probe!(trem.shape),
            probe!(duck.amount_db),
            probe!(duck.threshold_db),
            probe!(duck.release_ms),
            probe!(duck.swell),
            probe!(ceiling_db),
            probe!(levels.input_to_trem),
            probe!(levels.input_to_delay),
            probe!(levels.input_to_reverb),
            probe!(levels.trem_to_delay),
            probe!(levels.trem_to_reverb),
            probe!(levels.send),
            probe!(levels.trem_level),
            probe!(levels.delay_level),
            probe!(levels.late_level),
            probe!(levels.input_to_out),
            probe!(levels.mix),
            probe!(levels.output_gain),
        ]
    }

    /// The settings no preset is expected to move, each for a reason that is not taste.
    ///
    /// `freeze` holds whatever is in the tank and stops the input entering, and a preset is
    /// recalled into an empty tank, so one arriving frozen arrives silent. It is a
    /// performance control, as the mutes are in `dsp-plugins/src/presets.rs`.
    ///
    /// The next three have no control surface at all: `dsp-plugins/src/engine.rs` pins the
    /// tank's amplifier and takes the character in the loop, so a preset moving any of them
    /// would describe a sound no front end can play.
    ///
    /// The rest are the tremolo and the detuner's spread: stages the engine still runs that
    /// the two engine-backed panels hold rather than draw, each being a plugin of its own
    /// here. A preset asking for one loads as whatever the last preset left there, which is
    /// why the front ends test for it too. The Micropitch plugin sets a figure per voice
    /// rather than this one, so the detune a player hears comes from its own table.
    const EXEMPT: [&str; 13] = [
        "freeze",
        "tank_amp",
        "tank_drive",
        "character_in_loop",
        "trem.rate_hz",
        "trem.depth",
        "trem.stereo_phase",
        "trem.shape",
        "levels.input_to_trem",
        "levels.trem_to_delay",
        "levels.trem_to_reverb",
        "levels.trem_level",
        "micropitch_cents",
    ];

    /// The union of the presets moves every setting there is, bar the ones above.
    ///
    /// A control nothing demonstrates is a control nobody finds. The list is the only
    /// documentation of the parameter space that a player reads, so a setting absent from
    /// every entry is one whose existence has to be guessed from a knob.
    ///
    /// Both directions are checked. A setting no preset moves fails, and so does an
    /// exemption some preset has started moving, which is what stops the list above
    /// outliving its reasons.
    #[test]
    fn the_union_of_the_presets_leaves_no_setting_untouched() {
        let base = Settings::base();
        let all = all();
        let mut untouched: Vec<&str> = Vec::new();
        let mut stale: Vec<&str> = Vec::new();

        for (name, read) in probes() {
            let moved = all.iter().any(|p| read(&p.settings) != read(&base));
            match (moved, EXEMPT.contains(&name)) {
                (false, false) => untouched.push(name),
                (true, true) => stale.push(name),
                _ => {}
            }
        }

        assert!(
            untouched.is_empty(),
            "no preset moves these off their base value:\n  {}",
            untouched.join("\n  ")
        );
        assert!(
            stale.is_empty(),
            "these are exempt and a preset moves them anyway:\n  {}",
            stale.join("\n  ")
        );
    }

    /// The list above covers every field, and a new one fails here until it is added.
    ///
    /// Counted from `Settings::base`'s own pretty-printed form, which is one line per
    /// setting plus an opening line per tuple and nested struct. Not a tally for its own
    /// sake: without it a setting added to the struct is simply absent from the probes,
    /// and the coverage question then passes by not being asked.
    #[test]
    fn the_probe_list_is_every_setting_the_struct_has() {
        let printed = format!("{:#?}", Settings::base());
        let leaves = printed
            .lines()
            .filter(|line| {
                let t = line.trim();
                // A tuple field opens with its own name; a nested struct opens with its
                // type, and its fields are probed one by one rather than as a whole.
                t.ends_with('(') || (t.contains(": ") && t.ends_with(','))
            })
            .count();

        assert_eq!(
            leaves,
            probes().len(),
            "`Settings` prints {leaves} settings and the probe list holds {}",
            probes().len()
        );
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
    fn every_family_has_somewhere_to_start() {
        // A family with no preset is a list that opens on nothing for whoever is only
        // interested in that kind of sound.
        for family in [Family::Delay, Family::Modulation, Family::Reverb] {
            assert!(
                all().iter().any(|p| p.family == family),
                "{family:?} has no presets"
            );
        }
        // Every preset is audible from one half or the other, which is the only thing the
        // levels can be asked. The family is deliberately *not* derived from them, even
        // though every delay preset here now has its delay up: `Circulating Delay` was one
        // that did not, being a delay made entirely of the network, and it left because
        // this list is the FDN's and a circulating delay is a delay sound. ADR-0028's claim
        // that a ring at one injection point *is* a multi-tap delay is unaffected — the
        // Multitap plugin's `Circulating` preset is now where it is heard.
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
            assert!(s.delay_ms.0 > 0.0 && s.delay_ms.1 > 0.0, "{n}: zero delay");
            assert!(
                s.feedback.0.abs() < 1.0 && s.feedback.1.abs() < 1.0,
                "{n}: feedback {:?} does not decay",
                s.feedback
            );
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

    /// The circular sound, held at the level a user meets it: not a tap layout on a
    /// bare delay but the preset, through the whole chain.
    ///
    /// What makes it a circle rather than a train is that the figure ends in the centre
    /// and starts again at the same three places. A pattern that drifted, or whose last
    /// arrival was not the loop, would still measure as three echoes.
    #[test]
    fn the_circular_preset_comes_round_rather_than_marching_away() {
        let sr = 48_000.0;
        let preset = all()
            .into_iter()
            .find(|p| p.name == "Circular Delays")
            .expect("the preset is in the table");
        let mut engine = crate::Engine::new(sr, 256, 4.0, 0.5);
        let mut settings = preset.settings;
        // Wet, or the dry impulse is the loudest thing in the capture and the arrivals
        // are measured against it.
        settings.levels.mix = 1.0;
        let routing = settings.apply_to(&mut engine);

        let n = (sr * 1.1) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 0.25;
        let silence = vec![0.0f32; n];
        let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut at = 0;
        while at < n {
            let take = 256.min(n - at);
            engine.process(
                &routing,
                &input[at..at + take],
                &silence[at..at + take],
                &mut left[at..at + take],
                &mut right[at..at + take],
            );
            at += take;
        }

        let arrivals = arrivals(&left, &right, sr);
        assert_eq!(
            arrivals.len(),
            3,
            "the first lap is not three arrivals: {arrivals:?}"
        );
        // Three evenly spaced arrivals ending on the delay time, which is what "the lap
        // is the figure" means: the last one is the loop and the rest fill it.
        let base = settings.delay_ms.0;
        for (k, (ms, _)) in arrivals.iter().enumerate() {
            let want = base * (k + 1) as f32 / 3.0;
            assert!(
                (ms - want).abs() < 3.0,
                "arrival {k} landed at {ms:.1} ms, not {want:.1}"
            );
        }
        // Right, left, centre. The centre one is the loop, so the next lap starts from
        // the middle and goes the same way round again.
        let pans: Vec<f32> = arrivals.iter().map(|(_, balance)| *balance).collect();
        assert!(
            pans[0] > 0.9,
            "the first arrival is not hard right: {pans:?}"
        );
        assert!(pans[1] < -0.9, "the second is not hard left: {pans:?}");
        assert!(pans[2].abs() < 0.1, "the lap does not end centre: {pans:?}");
    }

    /// What Tri-Stereo claims: voices *placed* across the field, not pushed to its edges.
    ///
    /// The distinction is the whole preset. Width alternates the lines left and right, so
    /// a wide chorus has its voices at the two edges and nothing between them; four rings
    /// at full separation give each group its own place, and the lines inside a group are
    /// the voices there. Measured as where the first few arrivals sit: two of them hard
    /// out, two of them halfway, which no setting of Width produces.
    #[test]
    fn tri_stereo_places_its_voices_across_the_field_rather_than_at_its_edges() {
        let sr = 48_000.0;
        let preset = all()
            .into_iter()
            .find(|p| p.name == "Tri-Stereo")
            .expect("the preset is in the table");
        let mut settings = preset.settings;
        settings.levels.mix = 1.0;
        // The sweep moves the arrivals a few samples either way; this test is about
        // which side they are on.
        settings.late_mod_depth = 0.0;

        let mut engine = crate::Engine::new(sr, 256, 4.0, 0.5);
        let routing = settings.apply_to(&mut engine);
        let n = (sr * 0.1) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 0.5;
        let silence = vec![0.0f32; n];
        let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut at = 0;
        while at < n {
            let take = 256.min(n - at);
            engine.process(
                &routing,
                &input[at..at + take],
                &silence[at..at + take],
                &mut left[at..at + take],
                &mut right[at..at + take],
            );
            at += take;
        }

        // Balance by energy over a window: a centred voice is two equal-power halves and
        // reads quieter than a hard-panned one sample for sample.
        //
        // 14 ms, not the 12 it was: the lap's fourth voice landed at 11.96 ms, two samples
        // inside the window, and the eight samples the diffuser floor added to every loop
        // (`../primitives/allpass/README.md`) carried it to 12.12 ms and out. Nothing about
        // the preset changed —
        // every voice moved by the same eight samples and no balance moved at all — so the
        // window wanted margin rather than the figure it was balanced on. The second lap
        // starts at 15.4 ms, which is what this must stay clear of.
        let end = (14e-3 * sr) as usize;
        let mid: Vec<f32> = (0..end).map(|k| left[k].abs() + right[k].abs()).collect();
        let peak = mid.iter().fold(0.0f32, |m, s| m.max(*s));
        let half = (0.5e-3 * sr) as usize;
        let mut places = Vec::new();
        let mut last = 0usize;
        for k in 1..end - 1 {
            if mid[k] < 0.1 * peak || mid[k] < mid[k - 1] || mid[k] <= mid[k + 1] {
                continue;
            }
            if !places.is_empty() && k - last <= (0.4e-3 * sr) as usize {
                continue;
            }
            let lo = k.saturating_sub(half);
            let hi = (k + half).min(end - 1);
            let l: f32 = left[lo..=hi].iter().map(|s| s * s).sum();
            let r: f32 = right[lo..=hi].iter().map(|s| s * s).sum();
            places.push((r - l) / (r + l));
            last = k;
        }

        assert!(
            places.len() >= 4,
            "only {} voices in the first 12 ms: {places:?}",
            places.len()
        );
        let out = places.iter().filter(|b| b.abs() > 0.8).count();
        let between = places
            .iter()
            .filter(|b| (0.2..=0.8).contains(&b.abs()))
            .count();
        assert!(out >= 2, "nothing is at the edges: {places:?}");
        assert!(
            between >= 2,
            "nothing is between the edges, which is what Width already does: {places:?}"
        );
    }

    /// The claim the dual-digital preset makes: two delays that do not mix.
    ///
    /// Cross-feed at zero is what makes it two machines rather than one that bounces, and
    /// nothing else in the chain carries a repeat across — so the only place the sides
    /// meet is in time, where the short side's second repeat lands beside the long side's
    /// first. That coincidence is the sound; signal crossing over would not be.
    #[test]
    fn the_dual_digital_preset_keeps_its_two_sides_apart() {
        let sr = 48_000.0;
        let preset = all()
            .into_iter()
            .find(|p| p.name == "Dual Digital")
            .expect("the preset is in the table");
        let mut engine = crate::Engine::new(sr, 256, 4.0, 0.5);
        let mut settings = preset.settings;
        settings.levels.mix = 1.0;
        // The sweep would walk the arrivals a few samples either way, and this test is
        // about which channel they are in rather than exactly when.
        settings.mod_depth_ms = 0.0;
        let routing = settings.apply_to(&mut engine);

        // Long enough for the long sides second repeat, which is the arrival that is
        // unambiguously one sides alone.
        let n = (sr * 1.8) as usize;
        let mut input = vec![0.0f32; n];
        input[0] = 0.25;
        let silence = vec![0.0f32; n];
        let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut at = 0;
        while at < n {
            let take = 256.min(n - at);
            engine.process(
                &routing,
                &input[at..at + take],
                &silence[at..at + take],
                &mut left[at..at + take],
                &mut right[at..at + take],
            );
            at += take;
        }

        // Energy in a 10 ms window around a time, per side.
        let energy = |buf: &[f32], ms: f32| {
            let centre = (ms * 1e-3 * sr) as usize;
            let half = (5e-3 * sr) as usize;
            let lo = centre.saturating_sub(half);
            let hi = (centre + half).min(buf.len() - 1);
            buf[lo..=hi].iter().map(|s| s * s).sum::<f32>()
        };

        // The short side's repeats, at times the long side has nothing: the right channel
        // has to be silent there. Cross-feed is the only path between the sides and it is
        // symmetric, so one direction settles both — which is just as well, because the
        // long side has no arrival the short side is clear of. 398 x 2 is 796 against the
        // long side's 798, so every second lap the two land together. That near-miss is
        // the preset: a doubled hit the trains drift out of and back into, rather than
        // two trains that ignore each other.
        for ms in [398.0, 1194.0] {
            let (l, r) = (energy(&left, ms), energy(&right, ms));
            assert!(
                r < l * 1e-4,
                "at {ms} ms the right side hears the left side: {r:e} against {l:e}"
            );
        }
    }

    /// Arrival times in milliseconds and stereo balance, found as local maxima clear of
    /// the floor. Energy over the window rather than peak height: equal power makes a
    /// centred arrival's peak smaller than a hard-panned one's at the same level.
    #[cfg(test)]
    fn arrivals(left: &[f32], right: &[f32], sr: f32) -> Vec<(f32, f32)> {
        let n = left.len();
        let peak = left
            .iter()
            .zip(right.iter())
            .map(|(l, r)| l.abs() + r.abs())
            .fold(0.0f32, f32::max);
        let floor = 0.05 * peak;
        let guard = (2e-3 * sr) as usize;
        let mut found = Vec::new();
        let mut last = 0usize;
        for k in 1..n - 1 {
            let mag = left[k].abs() + right[k].abs();
            let rising = mag >= left[k - 1].abs() + right[k - 1].abs();
            let falling = mag > left[k + 1].abs() + right[k + 1].abs();
            if mag < floor || !(rising && falling) || (last > 0 && k - last <= guard) {
                continue;
            }
            let lo = k.saturating_sub(guard);
            let hi = (k + guard).min(n - 1);
            let (mut l2, mut r2) = (0.0f32, 0.0f32);
            for i in lo..=hi {
                l2 += left[i] * left[i];
                r2 += right[i] * right[i];
            }
            found.push((
                k as f32 * 1e3 / sr,
                if l2 + r2 > 0.0 {
                    (r2 - l2) / (r2 + l2)
                } else {
                    0.0
                },
            ));
            last = k;
        }
        found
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
