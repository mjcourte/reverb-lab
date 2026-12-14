//! Human-readable starting points.
//!
//! The parameter space this plugin exposes is continuous and largely unnamed, which is
//! the point of the design but makes it hard to explore: the interesting sounds are
//! regions, and nothing tells you where they are. These are coordinates with names on
//! them.
//!
//! Every preset carries a value for *every* parameter rather than a sparse set of
//! overrides. A preset that only changed some controls would leave the rest wherever the
//! last one put them, so "Plate" would sound different depending on what you tried
//! before it. Each literal below starts from [`Preset::base`] and overrides what it
//! needs, so the source stays short while the result stays complete.
//!
//! **Four parameters are deliberately exempt: the two mutes and the two solos.** They are
//! monitoring rather than sound, and the workflow they exist for is auditioning one half
//! while moving through presets — which a preset that cleared them would break on every
//! click. The risk the rule guards against is a preset that sounds wrong for an invisible
//! reason, and these four are not invisible: the editor lights them, and leaving a preset
//! silent is a state the user can see they caused. If that ever stops being true, the
//! exemption is the thing to revisit.
//!
//! The reverb presets sit on the coordinates of the measured landmarks in
//! `reverb_core::regions`, so "Hall" here and Hall there are the same place. The decay
//! times come from each region's `suggested_t60`, which the region metric deliberately
//! excludes — decay is independent of where you are on the spine, so a landmark can only
//! suggest one.

use nice_plug::prelude::*;

use crate::{
    ChannelMode, DelayFlavour, DelayRange, GatePosition, LineCount, MixTopology, ModShape,
    ReverbLabParams, TempoDivision,
};

/// A complete parameter snapshot.
///
/// Delay times are in milliseconds rather than normalised, because a normalised time
/// means nothing without knowing the range it sits in. They are converted on apply.
#[derive(Clone, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub channel_mode: ChannelMode,
    pub mix: f32,
    pub micropitch_cents: f32,
    pub micropitch_mix: f32,
    pub post_highpass: f32,
    pub post_lowpass: f32,
    pub range: DelayRange,
    pub delay_ms_l: f32,
    pub delay_ms_r: f32,
    pub delay_offset_l: f32,
    pub delay_offset_r: f32,
    pub delay_link: bool,
    pub delay_sync: bool,
    pub delay_div_l: TempoDivision,
    pub delay_div_r: TempoDivision,
    pub delay_feedback: f32,
    pub delay_feedback_r: f32,
    pub delay_fb_link: bool,
    pub delay_input_focus: f32,
    pub delay_crossfeed: f32,
    pub delay_damping: f32,
    pub delay_character: f32,
    pub delay_flavour: DelayFlavour,
    pub delay_char_in_loop: bool,
    pub delay_level: f32,
    pub delay_send: f32,
    /// Input -> Delay and Input -> Reverb. Sound rather than monitoring, so unlike the
    /// mutes and solos a preset does write them: a preset chosen while the halves are in
    /// series would otherwise not be the preset. Both default to unity here, which is
    /// what every preset written before R21 assumed without being able to say so.
    pub input_to_delay: f32,
    pub input_to_reverb: f32,
    pub mod_depth: f32,
    pub mod_rate: f32,
    pub mod_shape: ModShape,
    pub mod_stereo_phase: f32,
    pub late_predelay: f32,
    pub late_density: f32,
    pub late_lines: LineCount,
    pub late_topology: MixTopology,
    pub late_input_focus: f32,
    pub late_decay: f32,
    pub late_size: f32,
    pub late_freeze: bool,
    pub late_tone: f32,
    pub late_mod_depth: f32,
    pub late_mod_rate: f32,
    pub late_matrix_depth: f32,
    pub late_matrix_rate: f32,
    pub late_width: f32,
    pub late_ring_amount: f32,
    pub late_group_separation: f32,
    pub late_level: f32,

    pub gate_position: GatePosition,
    pub gate_threshold: f32,
    pub gate_range: f32,
    pub gate_ratio: f32,
    pub gate_attack: f32,
    pub gate_hold: f32,
    pub gate_release: f32,
}

impl Preset {
    /// The plugin's own defaults, and the starting point every preset overrides.
    pub fn base() -> Self {
        Self {
            name: "",
            note: "",
            channel_mode: ChannelMode::MonoToStereo,
            mix: 0.3,
            micropitch_cents: 9.0,
            micropitch_mix: 0.0,
            post_highpass: 20.0,
            post_lowpass: 20_000.0,
            range: DelayRange::Short,
            delay_ms_l: 250.0,
            delay_ms_r: 375.0,
            delay_offset_l: 0.0,
            delay_offset_r: 0.0,
            delay_link: false,
            delay_sync: false,
            delay_div_l: TempoDivision::Eighth,
            delay_div_r: TempoDivision::QuarterDotted,
            delay_feedback: 0.0,
            delay_feedback_r: 0.0,
            delay_fb_link: true,
            delay_input_focus: 0.0,
            delay_crossfeed: 0.0,
            delay_damping: 8_000.0,
            delay_character: 0.0,
            delay_flavour: DelayFlavour::Tape,
            delay_char_in_loop: true,
            delay_level: 0.0,
            delay_send: 0.0,
            input_to_delay: 1.0,
            input_to_reverb: 1.0,
            mod_depth: 0.0,
            mod_rate: 0.3,
            mod_shape: ModShape::Sine,
            mod_stereo_phase: 90.0,
            late_predelay: 20.0,
            late_density: 1.0,
            late_lines: LineCount::Sixteen,
            late_topology: MixTopology::Scatter,
            late_input_focus: 0.0,
            late_decay: 1.8,
            late_size: 1.0,
            late_freeze: false,
            late_tone: 0.5,
            late_mod_depth: 0.15,
            late_mod_rate: 0.7,
            late_matrix_depth: 0.25,
            late_matrix_rate: 0.11,
            late_width: 1.0,
            late_ring_amount: 1.0,
            late_group_separation: 0.0,
            late_level: 1.0,

            // Off in the base, so every existing preset is unchanged by the gate's
            // arrival. The rest are the settings a gate would want if it were switched
            // on, rather than neutral ones: a preset that turns it on should not also
            // have to supply six numbers to make it do anything.
            gate_position: GatePosition::Off,
            gate_threshold: -40.0,
            gate_range: 40.0,
            gate_ratio: 20.0,
            gate_attack: 1.0,
            gate_hold: 10.0,
            gate_release: 100.0,
        }
    }

    /// Write every value to the parameters, with the gesture calls the host needs so the
    /// change is recorded as automation rather than appearing out of nowhere.
    pub fn apply(&self, p: &ReverbLabParams, setter: &ParamSetter) {
        macro_rules! set {
            ($param:expr, $value:expr) => {{
                setter.begin_set_parameter($param);
                setter.set_parameter($param, $value);
                setter.end_set_parameter($param);
            }};
        }

        // The range has to be set before the times, because the times are normalised
        // within whatever range is active.
        set!(&p.range, self.range);
        set!(&p.channel_mode, self.channel_mode);
        set!(&p.mix, self.mix);
        set!(&p.micropitch_cents, self.micropitch_cents);
        set!(&p.micropitch_mix, self.micropitch_mix);
        set!(&p.post_highpass, self.post_highpass);
        set!(&p.post_lowpass, self.post_lowpass);
        set!(&p.delay_time_l, self.range.norm_from_ms(self.delay_ms_l));
        set!(&p.delay_time_r, self.range.norm_from_ms(self.delay_ms_r));
        set!(&p.delay_offset_l, self.delay_offset_l);
        set!(&p.delay_offset_r, self.delay_offset_r);
        set!(&p.delay_link, self.delay_link);
        set!(&p.delay_sync, self.delay_sync);
        set!(&p.delay_div_l, self.delay_div_l);
        set!(&p.delay_div_r, self.delay_div_r);
        set!(&p.delay_feedback, self.delay_feedback);
        set!(&p.delay_feedback_r, self.delay_feedback_r);
        set!(&p.delay_fb_link, self.delay_fb_link);
        set!(&p.delay_input_focus, self.delay_input_focus);
        set!(&p.delay_crossfeed, self.delay_crossfeed);
        set!(&p.delay_damping, self.delay_damping);
        set!(&p.delay_character, self.delay_character);
        set!(&p.delay_flavour, self.delay_flavour);
        set!(&p.delay_char_in_loop, self.delay_char_in_loop);
        set!(&p.delay_level, self.delay_level);
        set!(&p.delay_send, self.delay_send);
        set!(&p.input_to_delay, self.input_to_delay);
        set!(&p.input_to_reverb, self.input_to_reverb);
        set!(&p.mod_depth, self.mod_depth);
        set!(&p.mod_rate, self.mod_rate);
        set!(&p.mod_shape, self.mod_shape);
        set!(&p.mod_stereo_phase, self.mod_stereo_phase);
        set!(&p.late_predelay, self.late_predelay);
        set!(&p.late_density, self.late_density);
        set!(&p.late_lines, self.late_lines);
        set!(&p.late_topology, self.late_topology);
        set!(&p.late_input_focus, self.late_input_focus);
        set!(&p.late_decay, self.late_decay);
        set!(&p.late_size, self.late_size);
        set!(&p.late_freeze, self.late_freeze);
        set!(&p.late_tone, self.late_tone);
        set!(&p.late_mod_depth, self.late_mod_depth);
        set!(&p.late_mod_rate, self.late_mod_rate);
        set!(&p.late_matrix_depth, self.late_matrix_depth);
        set!(&p.late_matrix_rate, self.late_matrix_rate);
        set!(&p.late_width, self.late_width);
        set!(&p.late_ring_amount, self.late_ring_amount);
        set!(&p.late_group_separation, self.late_group_separation);
        set!(&p.late_level, self.late_level);
        set!(&p.gate_position, self.gate_position);
        set!(&p.gate_threshold, self.gate_threshold);
        set!(&p.gate_range, self.gate_range);
        set!(&p.gate_ratio, self.gate_ratio);
        set!(&p.gate_attack, self.gate_attack);
        set!(&p.gate_hold, self.gate_hold);
        set!(&p.gate_release, self.gate_release);
    }
}

/// Every preset, grouped loosely from delay to reverb.
///
/// Built once and handed to the editor as its user state, rather than rebuilt on every
/// frame of an immediate-mode GUI.
pub fn all() -> Vec<Preset> {
    vec![
        // ---- delay ----
        // The classic dimension sound: a few cents apart with a short delay on each
        // side, mostly dry. No reverb and almost no feedback — the width is entirely the
        // two sides refusing to agree on a pitch.
        Preset {
            name: "Micropitch",
            note: "Nine cents apart, short delays, no reverb. Width from disagreement.",
            range: DelayRange::Chorus,
            delay_ms_l: 12.0,
            delay_ms_r: 18.0,
            delay_link: false,
            delay_feedback: 0.0,
            delay_crossfeed: 0.0,
            delay_damping: 14_000.0,
            delay_level: 1.0,
            micropitch_cents: 9.0,
            micropitch_mix: 1.0,
            late_level: 0.0,
            mix: 0.45,
            ..Preset::base()
        },
        // A bucket-brigade echo. The one flavour whose signature is a coupling rather
        // than a colour: the delay time sets the clock and the clock drags the filters
        // with it, so this is murky at 320 ms and would be bright at 50.
        Preset {
            name: "Bucket Brigade",
            note: "Analog BBD. Brightness follows the delay time, as the clock does.",
            delay_ms_l: 320.0,
            delay_ms_r: 320.0,
            delay_link: true,
            delay_feedback: 0.55,
            delay_damping: 9_000.0,
            delay_character: 0.85,
            delay_flavour: DelayFlavour::Analog,
            delay_level: 1.0,
            late_level: 0.18,
            late_decay: 1.1,
            mix: 0.35,
            ..Preset::base()
        },
        // An early digital rack: eight bits and a held sample rate, both inside the
        // loop, so the grain rises to meet the tail instead of sitting on top of it.
        Preset {
            name: "Lo-Fi Digital",
            note: "8-bit in the loop. The grain accumulates as the repeats decay.",
            delay_ms_l: 250.0,
            delay_ms_r: 250.0,
            delay_link: true,
            delay_feedback: 0.6,
            delay_damping: 12_000.0,
            delay_character: 0.8,
            delay_flavour: DelayFlavour::Digital,
            delay_level: 1.0,
            late_level: 0.0,
            mix: 0.4,
            ..Preset::base()
        },
        Preset {
            name: "Slapback",
            note: "One short repeat, both sides together. No reverb at all.",
            // Committed to being a delay with a single repeat rather than a
            // short room. It was reading as half way between the two because the
            // sides were 110 and 125 ms: two distinct slaps 15 ms apart, which is
            // a doubling effect and smears into room-like width. Linked and equal
            // gives one crisp repeat. The room reading is already covered by
            // Ambience and Room, so nothing is left without a preset.
            delay_link: true,
            delay_damping: 6_000.0,
            delay_character: 0.25,
            // Four lines is a CPU ceiling only, and the late network is silent
            // here anyway, so this costs nothing and saves the work.
            late_lines: LineCount::Four,
            delay_ms_l: 115.0,
            delay_ms_r: 115.0,
            delay_level: 1.0,
            late_level: 0.0,
            mix: 0.34,
            ..Preset::base()
        },
        Preset {
            name: "Ping Pong Delay",
            note: "Input to one side, full cross-feed: repeats alternate.",
            delay_ms_l: 300.0,
            delay_ms_r: 300.0,
            delay_feedback: 0.55,
            delay_input_focus: 1.0,
            delay_crossfeed: 1.0,
            late_topology: MixTopology::PingPong,
            delay_damping: 6_000.0,
            delay_level: 1.0,
            // The late network is silent here, and Lines (Max) is only a CPU
            // ceiling, so four lines costs nothing in sound and saves the work.
            late_lines: LineCount::Four,
            late_level: 0.0,
            mix: 0.35,
            ..Preset::base()
        },
        Preset {
            name: "Dual Mono Delay",
            note: "Tempo-locked 1/4 and 1/8D, matched tails, sides never mix.",
            channel_mode: ChannelMode::DualMono,
            // Tempo locked, a quarter against a dotted eighth. The right line is
            // 0.75 as long so it repeats more often, and at equal feedback its
            // tail would be 0.75 as long too. g_r = g_l^0.75 brings them level:
            // measured 5.999 s both sides, against 5.999 and 4.499 unmatched.
            delay_sync: true,
            delay_div_l: TempoDivision::Quarter,
            delay_div_r: TempoDivision::EighthDotted,
            delay_fb_link: false,
            delay_feedback_r: 0.682,
            // Fallbacks if sync is switched off: the same times at 120 bpm.
            delay_ms_l: 500.0,
            delay_ms_r: 375.0,
            delay_feedback: 0.6,
            delay_level: 1.0,
            // The late network needs a ring topology and full separation for
            // Dual Mono to mean anything; the mode forces separation, and this
            // chooses the two rings it acts on.
            late_topology: MixTopology::TwoRings,
            late_group_separation: 1.0,
            late_level: 0.45,
            mix: 0.32,
            ..Preset::base()
        },
        Preset {
            name: "Tape Echo",
            note: "Darker repeats with a little wobble.",
            delay_ms_l: 280.0,
            delay_ms_r: 280.0,
            delay_feedback: 0.62,
            delay_damping: 3_200.0,
            // The name was doing the work the blocks now do: saturation that
            // builds on every repeat, and wow on top of the existing modulation.
            delay_character: 0.6,
            delay_flavour: DelayFlavour::Tape,
            delay_level: 1.0,
            delay_send: 0.25,
            // 0.15 of the Short range's 30 ms is 4.5 ms, which at 0.55 Hz is 26.7
            // cents of peak pitch deviation. Real tape wow and flutter is 1-3.5
            // cents; at 26.7 it reads as vibrato, and because a feedback delay
            // re-applies the offset every pass, late repeats drift further still.
            mod_depth: 0.02,
            mod_rate: 0.55,
            late_density: 0.5,
            late_decay: 1.2,
            late_level: 0.12,
            mix: 0.34,
            post_highpass: 90.0,
            ..Preset::base()
        },
        Preset {
            name: "Dotted 8th (sync)",
            note: "Tempo-synced dotted eighth, the classic rhythmic delay.",
            delay_sync: true,
            delay_div_l: TempoDivision::EighthDotted,
            delay_div_r: TempoDivision::EighthDotted,
            delay_link: true,
            delay_feedback: 0.45,
            delay_damping: 7_000.0,
            delay_level: 1.0,
            late_level: 0.25,
            late_decay: 1.4,
            mix: 0.3,
            ..Preset::base()
        },
        Preset {
            name: "Circulating Delay",
            note: "Ring topology, one injection point: taps walk the field.",
            range: DelayRange::Short,
            // Low density for discrete taps; the line count is the number of stops,
            // which under a ring is read as the count rather than a ceiling.
            late_density: 0.1,
            late_lines: LineCount::Eight,
            late_topology: MixTopology::PingPong,
            late_size: 1.6,
            late_input_focus: 1.0,
            late_width: 1.0,
            late_mod_depth: 0.0,
            late_decay: 4.0,
            late_tone: 0.7,
            late_predelay: 0.0,
            late_level: 1.0,
            delay_level: 0.0,
            mix: 0.4,
            ..Preset::base()
        },
        // ---- modulation ----
        Preset {
            name: "Chorus",
            note: "Short modulated delay, no feedback.",
            range: DelayRange::Chorus,
            delay_ms_l: 18.0,
            delay_ms_r: 24.0,
            mod_depth: 0.10,
            mod_rate: 0.8,
            mod_stereo_phase: 90.0,
            delay_level: 1.0,
            // The late network is silent here, and Lines (Max) is only a CPU
            // ceiling, so four lines costs nothing in sound and saves the work.
            late_lines: LineCount::Four,
            late_level: 0.0,
            mix: 0.5,
            ..Preset::base()
        },
        Preset {
            name: "Flange",
            note: "Very short delay, deep sweep, high feedback.",
            range: DelayRange::Flange,
            delay_ms_l: 3.0,
            delay_ms_r: 3.0,
            delay_feedback: 0.5,
            mod_depth: 0.28,
            mod_rate: 0.3,
            mod_stereo_phase: 0.0,
            delay_level: 1.0,
            // The late network is silent here, and Lines (Max) is only a CPU
            // ceiling, so four lines costs nothing in sound and saves the work.
            late_lines: LineCount::Four,
            late_level: 0.0,
            mix: 0.5,
            ..Preset::base()
        },
        // ---- reverb, on the measured landmarks ----
        Preset {
            name: "Ambience",
            note: "Short and bright. Space without a tail.",
            late_density: 0.55,
            late_size: 0.60,
            late_tone: 0.7,
            late_decay: 0.3,
            late_predelay: 8.0,
            mix: 0.22,
            ..Preset::base()
        },
        Preset {
            name: "Room",
            note: "Small, neutral, unobtrusive.",
            late_density: 0.68,
            late_size: 0.80,
            late_tone: 0.5,
            late_decay: 0.8,
            late_predelay: 12.0,
            mix: 0.25,
            ..Preset::base()
        },
        Preset {
            name: "Chamber",
            note: "Denser and longer than a room.",
            late_density: 0.80,
            late_size: 1.10,
            late_tone: 0.4,
            // Was 5 kHz of loop damping, inside the band that throbs.
            post_lowpass: 8_000.0,
            late_decay: 1.5,
            late_predelay: 18.0,
            mix: 0.34,
            post_highpass: 70.0,
            ..Preset::base()
        },
        Preset {
            name: "Plate",
            note: "Very dense, small, bright. The quickest of these to become noise.",
            late_density: 0.97,
            late_size: 0.70,
            late_tone: 0.8,
            late_decay: 2.2,
            late_predelay: 4.0,
            mix: 0.3,
            post_highpass: 80.0,
            ..Preset::base()
        },
        Preset {
            name: "Hall",
            note: "Large and darker. Slower to mix than the plate.",
            late_density: 0.85,
            late_size: 1.60,
            late_tone: 0.25,
            // Was 4 kHz of loop damping, the darkest and so the throbbiest.
            post_lowpass: 6_000.0,
            late_decay: 2.6,
            late_predelay: 28.0,
            mix: 0.3,
            post_highpass: 90.0,
            ..Preset::base()
        },
        Preset {
            name: "Cathedral",
            note: "As large and dark as it goes, with a longer bottom end.",
            late_density: 0.95,
            late_size: 2.00,
            // Mild in-loop damping with the darkness taken outside it. Heavy
            // in-loop damping narrows the band that is still decaying, and a
            // narrowband tail fluctuates in level by nature: measured envelope
            // throb fell from 17.0 % to 12.1 % at equal or greater darkness.
            late_tone: 0.17,
            post_lowpass: 2_200.0,
            late_decay: 6.0,
            late_predelay: 40.0,
            mix: 0.35,
            post_highpass: 100.0,
            ..Preset::base()
        },
        Preset {
            name: "Cloud",
            note: "Cathedral held far longer: a slow, wide, drifting wash.",
            // The regions module already called this what it is — a cloud is Cathedral
            // held for a long time, a landmark plus a deviation rather than a region of
            // its own. So it sits on Cathedral's coordinates and changes the decay.
            late_density: 1.0,
            late_size: 2.00,
            late_decay: 14.0,
            // Jot's mode-density criterion wants total delay >= 0.15 * T60. At size 2.0
            // the network holds 2.685 s, which covers T60 up to 17.9 s, so 14 s has
            // margin and 20 s would not: the ceiling here is the network, not the knob.
            late_tone: 0.35,
            post_lowpass: 3_500.0,
            late_predelay: 60.0,
            late_width: 1.0,
            // Slow drift rather than shimmer. Measurement says modulation does not touch
            // the envelope throb either way, so this is for character, not for smoothing.
            late_mod_depth: 0.15,
            late_mod_rate: 0.25,
            late_level: 1.0,
            delay_level: 0.0,
            mix: 0.5,
            post_highpass: 110.0,
            ..Preset::base()
        },
    ]
}

impl Preset {
    /// The resolved form: what this preset means to the engine, with ranges, links and
    /// divisions already worked out. Temporary scaffolding for the move of the table
    /// into `reverb-core`.
    #[cfg(test)]
    pub fn to_settings(&self) -> reverb_core::Settings {
        let (time_l, time_r) = if self.delay_sync {
            let l = self.delay_div_l.time_ms(120.0);
            let r = if self.delay_link {
                l
            } else {
                self.delay_div_r.time_ms(120.0)
            };
            (l, r)
        } else {
            let r = if self.delay_link {
                self.delay_ms_l
            } else {
                self.delay_ms_r
            };
            (self.delay_ms_l, r)
        };
        let fb_r = if self.delay_fb_link {
            self.delay_feedback
        } else {
            self.delay_feedback_r
        };
        reverb_core::Settings {
            channels: self.channel_mode.to_core(),
            delay_ms: (time_l, time_r),
            delay_offset: (self.delay_offset_l, self.delay_offset_r),
            feedback: (self.delay_feedback, fb_r),
            crossfeed: self.delay_crossfeed,
            delay_damping_hz: self.delay_damping,
            character: self.delay_character,
            flavour: self.delay_flavour.to_core(),
            character_in_loop: self.delay_char_in_loop,
            delay_input_focus: self.delay_input_focus,
            mod_depth_ms: self.mod_depth * self.range.max_mod_depth_ms(),
            mod_rate_hz: self.mod_rate,
            mod_shape: self.mod_shape.to_core(),
            mod_stereo_phase_turns: self.mod_stereo_phase / 360.0,
            predelay_ms: self.late_predelay,
            density: self.late_density,
            lines: self.late_lines.count(),
            topology: self.late_topology.to_core(),
            late_input_focus: self.late_input_focus,
            decay_secs: self.late_decay,
            size: self.late_size,
            freeze: self.late_freeze,
            tone: self.late_tone,
            late_mod_depth: self.late_mod_depth,
            late_mod_rate: self.late_mod_rate,
            matrix_depth: self.late_matrix_depth,
            matrix_rate: self.late_matrix_rate,
            width: self.late_width,
            ring_amount: self.late_ring_amount,
            group_separation: self.late_group_separation,
            micropitch_cents: self.micropitch_cents,
            micropitch_mix: self.micropitch_mix,
            post_hp_hz: self.post_highpass,
            post_lp_hz: self.post_lowpass,
            gate_at: self.gate_position.to_core(),
            gate: reverb_core::GateSettings {
                threshold_db: self.gate_threshold,
                range_db: self.gate_range,
                ratio: self.gate_ratio,
                attack_ms: self.gate_attack,
                hold_ms: self.gate_hold,
                release_ms: self.gate_release,
            },
            duck: reverb_core::DuckSettings::default(),
            ceiling_db: 0.0,
            levels: reverb_core::Levels {
                input_to_delay: self.input_to_delay,
                input_to_reverb: self.input_to_reverb,
                send: self.delay_send,
                delay_level: self.delay_level,
                late_level: self.late_level,
                mix: self.mix,
                output_gain: 1.0,
            },
        }
    }
}

#[cfg(test)]
mod port {
    use super::*;

    /// The table moved to `reverb-core` and this proves the move was exact.
    ///
    /// Temporary: it compares the parameter snapshots that used to live here against the
    /// resolved settings that now live there, preset by preset. It goes when this table
    /// does.
    #[test]
    fn the_core_table_is_this_table_resolved() {
        let here = all();
        let there = reverb_core::presets::all();
        assert_eq!(here.len(), there.len(), "the tables differ in length");
        for (mine, theirs) in here.iter().zip(there.iter()) {
            assert_eq!(mine.name, theirs.name);
            assert_eq!(mine.note, theirs.note);
            assert_eq!(
                mine.to_settings(),
                theirs.settings,
                "{} does not resolve to the settings in the core table",
                mine.name
            );
        }
    }
}
