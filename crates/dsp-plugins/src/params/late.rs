//! The late stage: the network, its tail, and what reaches it.

use nice_plug::prelude::*;

use super::smoothing::GAIN_SMOOTH_MS;
use crate::front::delay::shape_name;
use crate::units::{parse_shape, LineCount, MixTopology};
use crate::MAX_PREDELAY_MS;
use dsp_core::controls::tone::{HIGH_DECAY_RANGE, LOW_DECAY_RANGE};
use std::sync::Arc;

/// Size bounds. Named because the region reachability test sweeps them, and a test
/// carrying its own copy of a range is a test that stops meaning anything when the
/// range moves.
pub(crate) const LATE_SIZE_MIN: f32 = 0.25;
pub(crate) const LATE_SIZE_MAX: f32 = 2.0;

/// The controls that walk the one structure from a delay to a cloud, which every
/// engine-backed front end owns.
///
/// Split out of [`LateGroup`] because the Delay front end is owed these and not the rest.
/// ADR-0028 claims delay and reverb are one structure and Density is the control that walks
/// it, so a Delay plugin without Density would deny the thesis the project is built on.
/// Size, decay, tone and level come with it: Density chooses where on the axis you are, and
/// those four are what the position is heard as.
///
/// Line count and topology are here on narrower evidence, being the network's own structure
/// rather than front-panel controls for a delay. A ring is still a thing the network can be
/// wired into, and the Lab is the whole parameter set. See
/// `dsp-core/src/instrument/README.md`.
#[derive(Params)]
pub struct ContinuumGroup {
    #[id = "ldensity"]
    pub late_density: FloatParam,
    #[id = "llines"]
    pub late_lines: EnumParam<LineCount>,
    #[id = "ldecay"]
    pub late_decay: FloatParam,
    #[id = "lsize"]
    pub late_size: FloatParam,
    #[id = "ltone"]
    pub late_tone: FloatParam,
    #[id = "llowdec"]
    pub late_low_decay: FloatParam,
    #[id = "lhighdec"]
    pub late_high_decay: FloatParam,
}

/// How much of the tail reaches the output, alone, so a front end can leave it out.
///
/// Split from [`ContinuumGroup`] for the Reverb, where it is redundant: with no early stage
/// to balance against, the tail level and Mix are one gain in series. The Lab needs it,
/// because there it is what sets the early stage against the late one. Id unchanged.
#[derive(Params)]
pub struct LateMixGroup {
    #[id = "llevel"]
    pub late_level: FloatParam,
}

impl Default for LateMixGroup {
    fn default() -> Self {
        Self {
            late_level: FloatParam::new(
                "Reverb -> Out",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

impl ContinuumGroup {
    /// The group with the one default that differs between front ends supplied.
    ///
    /// Density and the reverb level are the only two: a Reverb opens as a cloud at full
    /// level and a Delay at the identity end of the same axis. The axis is shared
    /// (ADR-0028); where a front end starts on it is not.
    fn with_defaults(density: f32) -> Self {
        Self {
            // See dsp_core::controls::density for why those six are not independent.
            late_density: FloatParam::new(
                "Density",
                density,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // A CPU ceiling, not a sound-design control: the spine still walks the
            // whole journey, it just does so within this budget.
            late_lines: EnumParam::new("Lines (Max)", LineCount::Sixteen),

            late_decay: FloatParam::new(
                "Decay (T60)",
                1.8,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            late_size: FloatParam::new(
                "Size",
                1.0,
                FloatRange::Linear {
                    min: LATE_SIZE_MIN,
                    max: LATE_SIZE_MAX,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // In-loop, and the only control that can make a band ring LONGER than
            // the calibrated decay. A damping low-pass can only ever shorten.
            late_tone: FloatParam::new("Tone", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            late_low_decay: decay_trim("Low Decay", LOW_DECAY_RANGE),
            late_high_decay: decay_trim("High Decay", HIGH_DECAY_RANGE),
        }
    }

    /// Where a Delay front end opens: the identity end of the axis, with the network
    /// silent.
    ///
    /// An FDN whose mixing matrix is the identity is a bank of independent delay lines, so
    /// density at zero is not the reverb turned down, it is the delay (ADR-0028). The level
    /// is zero with it, and both controls are on the panel, so walking to a cloud is one
    /// gesture away rather than hidden.
    pub fn for_delay() -> Self {
        Self::with_defaults(0.0)
    }
}

impl Default for ContinuumGroup {
    /// Where the Lab and the Reverb open: a cloud at full level.
    fn default() -> Self {
        Self::with_defaults(1.0)
    }
}

/// Where the tail starts, where it is fed, and whether it moves: the network controls a
/// delay turns out to need.
///
/// Split out of [`LateGroup`] on the presets rather than on taste. These are not the
/// network interior, they are how a delay places and feeds a tail, and a front end that
/// could not reach them would load `Dual Mono Delay` quietly wrong. See
/// `dsp-core/src/instrument/README.md`.
///
/// The modulation rate travels with its depth even though no preset asks for it,
/// because a depth control whose rate lives on another panel is half a control.
#[derive(Params)]
pub struct TailGroup {
    #[id = "lpre"]
    pub late_predelay: FloatParam,
    #[id = "lmoddep"]
    pub late_mod_depth: FloatParam,
    #[id = "lmodrate"]
    pub late_mod_rate: FloatParam,
    #[id = "lmodshp"]
    pub late_mod_shape: FloatParam,
    #[id = "lmodskw"]
    pub late_mod_skew: FloatParam,
    #[id = "lmodbia"]
    pub late_mod_bias: FloatParam,
    #[id = "lmodjit"]
    pub late_mod_jitter: FloatParam,
}

impl Default for TailGroup {
    fn default() -> Self {
        Self {
            late_predelay: FloatParam::new(
                "Pre-delay",
                20.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: MAX_PREDELAY_MS,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // A static tail is heard as ringing even when it is spectrally smooth, and
            // this tail *is* smooth: 29.9 % late-band peakiness against 29.6 % for an
            // ideally diffuse reference. Diffusion was never the lever; modulation is, and
            // its effect is temporal, which no spectral measure sees.
            late_mod_depth: FloatParam::new(
                "Reverb Mod Depth",
                0.15,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 3.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

            late_mod_rate: FloatParam::new(
                "Reverb Mod Rate",
                0.7,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 5.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // The same four the delay sweep has, on the network's own oscillator. Safe at
            // every setting for a reason that is the mixer's rather than theirs: a line
            // sweep moves a read position and never touches the matrix, so no waveform
            // here can cost the losslessness `dsp-core/src/fdn/README.md` guarantees.
            late_mod_shape: wave_shape("Reverb Mod Shape"),
            late_mod_skew: wave_skew("Reverb Mod Skew"),
            late_mod_bias: wave_bias("Reverb Mod Bias"),
            late_mod_jitter: wave_jitter("Reverb Mod Jitter"),
        }
    }
}

/// The four that shape one of the network's oscillators, one constructor each, so the
/// line, matrix and spread sweeps cannot come to disagree about a range.
///
/// The shape is the whole axis, triangle to square with the sine at zero, and its readout
/// names them. The Micropitch and the Flutter take theirs from here too.
pub(crate) fn wave_shape(name: &str) -> FloatParam {
    FloatParam::new(
        name,
        0.0,
        FloatRange::Linear {
            min: -1.0,
            max: 1.0,
        },
    )
    .with_value_to_string(Arc::new(shape_name))
    .with_string_to_value(Arc::new(parse_shape))
}

fn wave_skew(name: &str) -> FloatParam {
    FloatParam::new(
        name,
        0.0,
        FloatRange::Linear {
            min: -1.0,
            max: 1.0,
        },
    )
    .with_value_to_string(formatters::v2s_f32_rounded(2))
}

fn wave_bias(name: &str) -> FloatParam {
    wave_skew(name)
}

fn wave_jitter(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// The network's shape: how the lines are grouped, where the input enters, and how far
/// apart the groups are held.
///
/// Its own group because the Reverb holds all four while the Lab shows them. Against
/// Scatter at sixteen lines they move nothing an ear is given to notice, density and mixing
/// time and T60 coming out flat across every ring count, and the first three only do
/// anything once the fourth is up (`--bin topology`). The ids are the ones they had in
/// `ContinuumGroup`, `TailGroup` and `LateGroup`: a group is where a parameter is declared
/// and an id is what a host stores.
#[derive(Params)]
pub struct NetworkShapeGroup {
    #[id = "ltopo"]
    pub late_topology: EnumParam<MixTopology>,
    #[id = "linfocus"]
    pub late_input_focus: FloatParam,
    #[id = "lringamt"]
    pub late_ring_amount: FloatParam,
    #[id = "lgsep"]
    pub late_group_separation: FloatParam,
}

impl Default for NetworkShapeGroup {
    fn default() -> Self {
        Self {
            late_topology: EnumParam::new("Mix Topology", MixTopology::Scatter),

            late_input_focus: FloatParam::new(
                "Input Focus",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_ring_amount: FloatParam::new(
                "Ring Amount",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_group_separation: FloatParam::new(
                "Ring Separation",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

/// The network: everything behind the delay, which ADR-0053 gives to the Reverb front end
/// and, in part, to the Delay one.
///
/// The Delay front end needs `late_density`, `late_size`, `late_decay`, `late_tone` and
/// `late_level` whatever else it does without: Density is the control that walks a delay to
/// a cloud (ADR-0028).
#[derive(Params)]
pub struct LateGroup {
    #[id = "lmtxdep"]
    pub late_matrix_depth: FloatParam,
    #[id = "lmtxrate"]
    pub late_matrix_rate: FloatParam,
    #[id = "ldstdep"]
    pub late_dist_depth: FloatParam,
    #[id = "ldstrate"]
    pub late_dist_rate: FloatParam,
    #[id = "lmtxshp"]
    pub late_matrix_shape: FloatParam,
    #[id = "lmtxskw"]
    pub late_matrix_skew: FloatParam,
    #[id = "lmtxbia"]
    pub late_matrix_bias: FloatParam,
    #[id = "lmtxjit"]
    pub late_matrix_jitter: FloatParam,
    #[id = "ldstshp"]
    pub late_dist_shape: FloatParam,
    #[id = "ldstskw"]
    pub late_dist_skew: FloatParam,
    #[id = "ldstbia"]
    pub late_dist_bias: FloatParam,
    #[id = "ldstjit"]
    pub late_dist_jitter: FloatParam,
    #[id = "lwidth"]
    pub late_width: FloatParam,
    #[id = "lfreeze"]
    pub late_freeze: BoolParam,
}

/// The tail's monitor switch, alone, so a front end can leave it out.
///
/// Split from [`LateGroup`] for the Reverb, where it is half a control: the other side,
/// `delay_mute`, is in a group that front end already holds, and on a panel with one stage
/// muting that stage is the bypass the host provides. Id unchanged.
#[derive(Params)]
pub struct MonitorGroup {
    #[id = "lmute"]
    pub late_mute: BoolParam,
}

impl Default for MonitorGroup {
    fn default() -> Self {
        Self {
            late_mute: BoolParam::new("Mute Reverb", false),
        }
    }
}

impl Default for LateGroup {
    fn default() -> Self {
        Self {
            // Movement without pitch movement. Delay modulation resamples, so it shifts
            // pitch, and in a feedback loop every pass shifts it again: 0.5 ms measured
            // 59.7 cents of spread in a three-second tail against the 3.8 cents a single
            // pass predicts. Rotating the mixing matrix resamples nothing, so the same
            // amount of movement costs 0.55 cents instead. Lossless at every setting,
            // measured to +0.08 dB at full depth.
            late_matrix_depth: FloatParam::new(
                "Matrix Mod Depth",
                0.25,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_matrix_rate: FloatParam::new(
                "Matrix Mod Rate",
                0.11,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 4.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Unipolar, and the panel calls it Spread rather than Focus: it rests at the
            // input spread over every line and reaches toward one, so what the control
            // does is take the spread away and give it back. Focus itself is held at rest
            // here (`--bin distribution`).
            late_dist_depth: FloatParam::new(
                "Spread Mod Depth",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            late_dist_rate: FloatParam::new(
                "Spread Mod Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 4.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Each sweep is its own oscillator, so each gets the line sweep's four.
            late_matrix_shape: wave_shape("Matrix Mod Shape"),
            late_matrix_skew: wave_skew("Matrix Mod Skew"),
            late_matrix_bias: wave_bias("Matrix Mod Bias"),
            late_matrix_jitter: wave_jitter("Matrix Mod Jitter"),
            late_dist_shape: wave_shape("Spread Mod Shape"),
            late_dist_skew: wave_skew("Spread Mod Skew"),
            late_dist_bias: wave_bias("Spread Mod Bias"),
            late_dist_jitter: wave_jitter("Spread Mod Jitter"),

            // Promoted out of the density macro: the spine widened the image as density
            // rose, which is right for a reverb and wrong for a sparse circulating delay,
            // where at density 0.10 it gave a spread of 0.300 and the taps nearly
            // collapsed to the centre.
            late_width: FloatParam::new("Width", 1.0, FloatRange::Linear { min: 0.0, max: 2.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Infinite hold. Nearly free because the mixing matrix is orthogonal at
            // every setting, so unity gains preserve the state's energy exactly.
            late_freeze: BoolParam::new("Freeze", false),
        }
    }
}

/// A factor on what Tone asks of one end of the spectrum, resting where it changes nothing.
fn decay_trim(name: &str, (min, max): (f32, f32)) -> FloatParam {
    FloatParam::new(name, 1.0, FloatRange::Linear { min, max })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// A stand-alone network's decay, for a front end that carries one of its own: the Cascade
/// and the Voicing. Skewed, because the difference between half a second and one is a
/// room and the difference between fifteen and sixteen is nothing.
pub(crate) fn network_decay_param() -> FloatParam {
    FloatParam::new(
        "Decay (T60)",
        3.0,
        FloatRange::Skewed {
            min: 0.3,
            max: 20.0,
            factor: FloatRange::skew_factor(-2.0),
        },
    )
    .with_unit(" s")
    .with_value_to_string(formatters::v2s_f32_rounded(2))
}

/// A stand-alone network's damping, the frequency above which it loses its top faster.
pub(crate) fn network_damping_param() -> FloatParam {
    FloatParam::new(
        "Damping",
        8_000.0,
        FloatRange::Skewed {
            min: 1_000.0,
            max: 20_000.0,
            factor: FloatRange::skew_factor(-1.5),
        },
    )
    .with_unit(" Hz")
    .with_value_to_string(formatters::v2s_f32_rounded(0))
}
