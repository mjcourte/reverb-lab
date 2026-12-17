//! The Mono Delay front end: one line, read once.
//!
//! What it is and why it is shaped this way: `README.md`.
//!
//! **The workhorse, and the plugin the other two are specialisations of.** One time, one
//! feedback, one read — which is every delay anybody reaches for by default, and which the
//! Multitap could express but only by leaving its grid at a single tap and its Spread at
//! zero. A panel that has to be talked down to its ordinary case is the wrong panel for the
//! ordinary case, so this is the ordinary case with nothing to talk down.
//!
//! **There is no Cross-feed here, and that is measured rather than assumed.** The write is
//! `line0 <- (1-c)*f0 + c*f1` against `line1 <- c*f0 + (1-c)*f1`, so a symmetric cross-feed
//! rotates the pair and leaves the sum `f0 + f1` untouched. With one time and one read the
//! two lines hold the same samples anyway, so the rotation has nothing to rotate: cross-feed
//! at 0 and at 1 measure identical to 0.000000. It is omitted because it would be a knob
//! that cannot move the output, not to keep the panel small.
//! `a_symmetric_crossfeed_is_invisible_through_a_spread_tap` holds the general statement.
//!
//! The resolve is [`mono_setting`], and the mapping it builds lives in `dsp-core` rather
//! than here: [`DelaySetting`] is what [`dsp_core::Settings::apply_to`] uses too, so what a
//! delay time means is one fact and not two (`dsp-core/src/instrument/README.md`).

mod presets;
#[cfg(test)]
mod tests;

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
pub use presets::{Preset, PRESETS};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::editor::{
    choice, chrome, knob, knob_enabled, knob_switched, knobs, picker, scope, section,
    sweep_picture, title, user_bank_row, SweepVoice, Trace, UserBank, KNOB_CELL_HEIGHT, KNOB_WIDTH,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{
    format_ms, host_tempo, parse_leading_f32, set_host_tempo, InputMode, Medium, TempoDivision,
    DEFAULT_TEMPO,
};
use crate::VENDOR_NAME;
use dsp_core::controls::character::Flavour;
use dsp_core::controls::delay::DelaySetting;
use dsp_core::dynamics::follower::Dynamics;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};

use dsp_core::{Biquad, DenormalGuard, ModMapping, StereoDelay};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Mono Delay";

/// How small the window may be dragged. Below this the grid starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(900.0, 420.0);

const LEVEL_SMOOTH_MS: f32 = 20.0;

/// The longest the base read may be set to.
///
/// The Dual Delay's two seconds, because this plugin has the Dual's reason and not the tap
/// delays'. There a tap sits at a multiple of the base, so the widest spacing already puts
/// the last arrival at four times this figure, and two seconds would send it eight seconds
/// out. One line read once has no multiplier, so the ceiling is the one a delay wants.
pub(crate) const MAX_TIME_MS: f32 = 2_000.0;

/// The shortest, which is a flange rather than a delay.
pub(crate) const MIN_TIME_MS: f32 = 0.1;

/// How much of the knob's travel the short end gets. See the Dual Delay's own note.
const TIME_SKEW: f32 = -2.5;

/// Delay-line allocation bound, in seconds.
///
/// There is one read and the offset adds a whole time on top of it, so the longest is twice
/// [`MAX_TIME_MS`] with the sweep's excursion after it. The tap delays multiply this by
/// their widest spacing as well; this plugin has no taps, and carrying their factor here
/// held four megabytes a channel that nothing could ever read. The delay clamps a read it
/// cannot serve rather than failing, so getting this wrong is silent: the furthest read
/// would quietly collapse onto the end of the line.
const MAX_DELAY_SECS: f32 = 2.0 * MAX_TIME_MS / 1000.0 + 0.5;

/// The widest sweep the Depth control will ask for, whatever the time is.
const MAX_SWEEP_MS: f32 = 60.0;

/// How much of the base read's own time the sweep may use.
///
/// At most one half, so the deepest swing leaves the read pointer at half the resting time
/// rather than near zero. A tap's own `depth_scale` only ever scales *down* from this, so
/// bounding the base read bounds every tap with it.
const SWEEP_SHARE: f32 = 0.5;

/// How the sweep reaches the delay time. See the Dual Delay's note: Linear is what
/// [`StereoDelay`] defaults to and therefore what is played, and the clock mapping wants a
/// measurement before the device is allowed to choose it.
const SWEEP_MAPPING: ModMapping = ModMapping::Linear;

/// The window this front end opens at, for `cargo xtask render` and the glyph test.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Mono.measured_size()
}

/// How wide the sweep picture is drawn, and how tall.
const SCOPE_SIZE: egui::Vec2 = egui::Vec2::new(4.0 * KNOB_WIDTH, 2.0 * KNOB_CELL_HEIGHT);

/// The gap between the picture and the knobs under it.
const SCOPE_KNOB_GAP: f32 = 6.0;

/// How wide the preset menu is drawn, so the longest name does not set the header's width.
const PRESET_MENU_WIDTH: f32 = 4.0 * KNOB_WIDTH;

#[derive(Params)]
pub struct MonoParams {
    pub editor_state: Arc<EguiEditorState>,

    /// What the line is fed. The dry path is untouched by it.
    #[id = "input"]
    pub input: EnumParam<InputMode>,

    // ---- The line ----
    #[id = "mtime"]
    pub time: FloatParam,
    #[id = "msync"]
    pub sync: BoolParam,
    #[id = "mdiv"]
    pub div: EnumParam<TempoDivision>,
    #[id = "moff"]
    pub offset: FloatParam,
    #[id = "mfb"]
    pub feedback: FloatParam,
    #[id = "mdamp"]
    pub damping: FloatParam,
    #[id = "mdiff"]
    pub diffusion: FloatParam,

    // ---- The medium ----
    #[id = "mchar"]
    pub character: FloatParam,
    #[id = "mflav"]
    pub device: EnumParam<Medium>,

    // ---- The sweep ----
    #[id = "moddepth"]
    pub mod_depth: FloatParam,
    #[id = "modrate"]
    pub mod_rate: FloatParam,
    #[id = "modaxis"]
    pub mod_shape: FloatParam,
    #[id = "modskew"]
    pub mod_skew: FloatParam,
    #[id = "modbias"]
    pub mod_bias: FloatParam,
    #[id = "modjit"]
    pub mod_jitter: FloatParam,

    // ---- Ducking ----
    #[id = "duckamt"]
    pub duck_amount: FloatParam,
    #[id = "duckthr"]
    pub duck_threshold: FloatParam,
    #[id = "duckrel"]
    pub duck_release: FloatParam,

    // ---- Output ----
    #[id = "posthp"]
    pub post_highpass: FloatParam,
    #[id = "postlp"]
    pub post_lowpass: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// The host's tempo, shared back so the panel reads the same one `process` played.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,

    /// The resolved base time in milliseconds, for the offset readout and the per-tap
    /// spacing readouts — all of which are closures with no parameters to read. See the
    /// Dual Delay's own note for why the *resolve* does not touch this.
    #[persist = "timems"]
    pub time_state: Arc<AtomicU32>,
}

fn clamp_axis(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -1.0,
            max: 1.0,
        },
    )
    .with_value_to_string(formatters::v2s_f32_rounded(2))
}

impl MonoParams {
    pub fn new(time_state: Arc<AtomicU32>) -> Self {
        Self {
            editor_state: default_state(),

            input: EnumParam::new("Delay Input", InputMode::Mono),

            time: FloatParam::new(
                "Delay Time",
                300.0,
                FloatRange::Skewed {
                    min: MIN_TIME_MS,
                    max: MAX_TIME_MS,
                    factor: FloatRange::skew_factor(TIME_SKEW),
                },
            )
            .with_value_to_string(Arc::new(format_ms))
            .with_string_to_value(Arc::new(parse_leading_f32)),

            sync: BoolParam::new("Delay Sync", false),
            div: EnumParam::new("Delay Div", TempoDivision::Eighth),

            offset: FloatParam::new(
                "Delay Offset",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            feedback: FloatParam::new(
                "Delay Feedback",
                0.35,
                FloatRange::Linear { min: 0.0, max: 1.5 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            damping: FloatParam::new(
                "Delay Damping",
                8_000.0,
                FloatRange::Skewed {
                    min: 200.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            diffusion: FloatParam::new(
                "Delay Diffusion",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            character: FloatParam::new(
                "Delay Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            device: EnumParam::new("Character Device", Medium::Tape),

            mod_depth: FloatParam::new("Mod Depth", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            mod_rate: FloatParam::new(
                "Mod Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 30.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            mod_shape: FloatParam::new(
                "Mod Shape",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(crate::front::delay::shape_name)),

            mod_skew: clamp_axis("Mod Skew", 0.0),
            mod_bias: clamp_axis("Mod Bias", 0.0),

            mod_jitter: FloatParam::new(
                "Mod Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            duck_amount: FloatParam::new(
                "Duck",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            duck_threshold: FloatParam::new(
                "Duck Thresh",
                -24.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            duck_release: FloatParam::new(
                "Duck Release",
                180.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_highpass: FloatParam::new(
                "Wet High-pass",
                POST_HP_MIN_HZ,
                FloatRange::Skewed {
                    min: POST_HP_MIN_HZ,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_lowpass: FloatParam::new(
                "Wet Low-pass",
                POST_LP_MAX_HZ,
                FloatRange::Skewed {
                    min: 1_000.0,
                    max: POST_LP_MAX_HZ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 2.0,
                    factor: FloatRange::gain_skew_factor(-30.0, 6.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
            time_state,
        }
    }
}

/// The widest sweep the live time can take, in milliseconds.
pub(crate) fn sweep_ceiling_ms(time_ms: f32) -> f32 {
    (time_ms * SWEEP_SHARE).min(MAX_SWEEP_MS)
}

/// Where the line rests, in milliseconds, whichever control is deciding.
fn resolved_time(p: &MonoParams, bpm: f32) -> f32 {
    if p.sync.value() {
        p.div.value().time_ms(bpm)
    } else {
        p.time.value()
    }
}

/// Publish the resolved time for the offset and spacing readouts.
fn publish_time(p: &MonoParams) {
    let t = resolved_time(p, host_tempo(&p.tempo));
    p.time_state.store(t.to_bits(), Ordering::Relaxed);
}

/// Every setting this panel holds, as the one thing `dsp-core` applies.
///
/// Both lines get the same time, which is what makes this a single-line delay.
///
/// `StereoDelay` always has two, and holding them together is what leaves nothing for a
/// cross-feed to rotate — the reason there is no such control here, measured rather than
/// assumed. The input mode is read in `process` instead of here: it decides what feeds the
/// pair and what comes out of it, neither of which is a figure the line is set from.
pub fn mono_setting(p: &MonoParams) -> DelaySetting {
    let time = resolved_time(p, host_tempo(&p.tempo));

    DelaySetting {
        time_ms: (time, time),
        offset: (p.offset.value(), p.offset.value()),
        feedback: (p.feedback.value(), p.feedback.value()),
        damping_hz: p.damping.value(),
        diffusion: p.diffusion.value(),
        // Clean is the absence of a medium, so it reaches a clean path through an amount of
        // zero rather than through a set of blocks of its own.
        flavour: p.device.value().to_core().unwrap_or(Flavour::Digital),
        character: match p.device.value().to_core() {
            Some(_) => p.character.value(),
            None => 0.0,
        },
        // Always inside the loop. Outside it the blocks colour the summed output once, so
        // every repeat is coloured identically — which is not what a medium does to a train
        // of repeats, and not what anyone reached for this plugin to hear.
        character_in_loop: true,
        mod_depth_ms: p.mod_depth.value() * sweep_ceiling_ms(time),
        mod_rate_hz: p.mod_rate.value(),
        mod_skew: p.mod_skew.value(),
        mod_shape_axis: p.mod_shape.value(),
        mod_bias: p.mod_bias.value(),
        mod_jitter: p.mod_jitter.value(),
        // Nothing: the two sides read one line at one time, so a phase offset between them
        // would be a stereo relationship the grid has not been told about. Width here is the
        // taps' own pans, which is the point of the plugin.
        mod_stereo_phase_turns: 0.0,
        ..DelaySetting::default()
    }
}

impl Default for MonoParams {
    fn default() -> Self {
        Self::new(Arc::new(AtomicU32::new(300.0f32.to_bits())))
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct BitShopMono {
    params: Arc<MonoParams>,
    delay: StereoDelay,
    duck: Dynamics,
    fed: (Vec<f32>, Vec<f32>),
    dry: (Vec<f32>, Vec<f32>),
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopMono {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: Arc::new(MonoParams::default()),
            delay: StereoDelay::new(sample_rate, MAX_DELAY_SECS),
            duck: Dynamics::new(sample_rate),
            fed: (Vec::new(), Vec::new()),
            dry: (Vec::new(), Vec::new()),
            post_hp: [Biquad::default(), Biquad::default()],
            post_lp: [Biquad::default(), Biquad::default()],
            post_hp_hz: f32::NAN,
            post_lp_hz: f32::NAN,
            sample_rate,
        }
    }
}

impl Plugin for BitShopMono {
    const NAME: &'static str = TITLE;
    const VENDOR: &'static str = VENDOR_NAME;
    const URL: &'static str = env!("CARGO_PKG_HOMEPAGE");
    const EMAIL: &'static str = "noreply@bitshop.dev";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = EguiEditor<MonoApp>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        create(self.params.clone())
    }

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.delay.set_sample_rate(self.sample_rate, MAX_DELAY_SECS);
        self.duck.prepare(self.sample_rate);
        let n = (buffer_config.max_buffer_size as usize).max(1);
        for buf in [
            &mut self.fed.0,
            &mut self.fed.1,
            &mut self.dry.0,
            &mut self.dry.1,
        ] {
            buf.resize(n, 0.0);
        }
        true
    }

    fn reset(&mut self) {
        self.delay.clear();
        self.duck.reset();
        for f in self.post_hp.iter_mut().chain(self.post_lp.iter_mut()) {
            f.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        publish_time(&p);

        mono_setting(&p).apply_to(&mut self.delay);

        self.duck.set_amount_db(p.duck_amount.value());
        self.duck.set_threshold_db(p.duck_threshold.value());
        self.duck
            .set_release_ms(p.duck_release.value(), self.sample_rate);

        let (hp_hz, lp_hz) = (p.post_highpass.value(), p.post_lowpass.value());
        if hp_hz != self.post_hp_hz {
            self.post_hp_hz = hp_hz;
            for f in &mut self.post_hp {
                f.set_highpass(hp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        if lp_hz != self.post_lp_hz {
            self.post_lp_hz = lp_hz;
            for f in &mut self.post_lp {
                f.set_lowpass(lp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        let hp_on = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_on = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_on {
            for f in &mut self.post_hp {
                f.reset();
            }
        }
        if !lp_on {
            for f in &mut self.post_lp {
                f.reset();
            }
        }

        let channels = p.input.value().to_core();

        let slice = buffer.as_slice();
        let (left, right) = slice.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);

        if channels.stereo_in() {
            self.fed.0[..n].copy_from_slice(&self.dry.0[..n]);
            self.fed.1[..n].copy_from_slice(&self.dry.1[..n]);
        } else {
            for k in 0..n {
                let mono = (self.dry.0[k] + self.dry.1[k]) * 0.5;
                self.fed.0[k] = mono;
                self.fed.1[k] = mono;
            }
        }

        self.delay
            .process(&self.fed.0[..n], &self.fed.1[..n], left, right);

        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if hp_on {
                wl = self.post_hp[0].process(wl);
                wr = self.post_hp[1].process(wr);
            }
            if lp_on {
                wl = self.post_lp[0].process(wl);
                wr = self.post_lp[1].process(wr);
            }
            let (wl, wr) = self
                .duck
                .process_sample(wl, wr, self.dry.0[k], self.dry.1[k]);

            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (self.dry.0[k] * (1.0 - mix) + wl * mix) * gain;
            right[k] = (self.dry.1[k] * (1.0 - mix) + wr * mix) * gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopMono {
    const CLAP_ID: &'static str = "dev.bitshop.mono";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("One delay line, with the medium and the sweep that colour it");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopMono {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision
    /// loads the wrong plugin's state into this one. New, because this plugin is new — the
    /// Delay kept its own when the taps left, since it is the one that was there.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMonoDelay";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

pub struct MonoApp {
    params: Arc<MonoParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source
    /// and so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MonoApp {
    fn build(
        &mut self,
        _egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        self.gui = Some(nice_gui_ctx);
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        panel(
            ui,
            &self.params,
            &gui.param_setter(),
            &mut self.preset,
            &mut self.bank,
        );
    }
}

pub fn panel(
    ui: &mut egui::Ui,
    p: &MonoParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    publish_time(p);

    chrome(ui, "bitshop-mono", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            ui.horizontal_top(|ui| {
                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
                    });
                });

                // Damping sits here beside Character for the reason the Dual Delay gives:
                // they are the two halves of one question, and the spine already takes the
                // one as an argument to the other.
                section(ui, "Medium", None, |ui| {
                    ui.horizontal_top(|ui| {
                        choice(ui, "Device", &p.device, setter);
                        ui.vertical(|ui| {
                            knobs(ui, |ui| {
                                knob(ui, "Character", &p.character, setter);
                                knob(ui, "Damping", &p.damping, setter);
                                knob(ui, "Diffusion", &p.diffusion, setter);
                            });
                        });
                    });
                });

                section(ui, "Output", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Wet HP", &p.post_highpass, setter);
                        knob(ui, "Wet LP", &p.post_lowpass, setter);
                        knob(ui, "Mix", &p.mix, setter);
                        knob(ui, "Out Gain", &p.output_gain, setter);
                    });
                });
            });

            ui.horizontal_top(|ui| {
                section(ui, "Line", None, |ui| {
                    // One row: three knobs is the whole line, and a second row here left
                    // the box as tall as the Modulation beside it for a third of the controls.
                    knobs(ui, |ui| {
                        knob_switched(ui, "Time", &p.time, &p.div, &p.sync, setter);
                        knob(ui, "Offset", &p.offset, setter);
                        knob(ui, "Feedback", &p.feedback, setter);
                    });
                });

                section(ui, "Modulation", None, |ui| {
                    // Depth and Rate beside the picture they describe, the four that shape
                    // the curve underneath it, as the Dual Delay and Modulation lay them
                    // out. No Stereo: that control offsets one line's sweep against the
                    // other's, and there is one line.
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            knob(ui, "Depth", &p.mod_depth, setter);
                            knob(ui, "Rate", &p.mod_rate, setter);
                        });
                        ui.vertical(|ui| {
                            sweep_view(ui, p);
                            ui.add_space(SCOPE_KNOB_GAP);
                            centred_knobs(ui, 4, |ui| {
                                knob(ui, "Shape", &p.mod_shape, setter);
                                knob(ui, "Skew", &p.mod_skew, setter);
                                knob(ui, "Bias", &p.mod_bias, setter);
                                knob(ui, "Jitter", &p.mod_jitter, setter);
                            });
                        });
                    });
                });
            });
        });
    })
}

/// Centre a row of `n` knobs under the picture above it.
///
/// The row is narrower than the trace, and left-aligned it reads as a row that ran out
/// rather than as a row belonging to the picture.
fn centred_knobs(ui: &mut egui::Ui, n: usize, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let slack = SCOPE_SIZE.x - n as f32 * KNOB_WIDTH;
        ui.add_space((slack * 0.5).max(0.0));
        body(ui);
    });
}

/// The picture: what the sweep does to each tap, in milliseconds about where it rests.
///
/// One trace per tap that is heard, because each has its own depth and its own place in the
/// cycle — which is the whole of what the two new rows buy, and the only way to see at a
/// glance whether four voices are spread around the turn or stacked on top of each other.
fn sweep_view(ui: &mut egui::Ui, p: &MonoParams) {
    let time = resolved_time(p, host_tempo(&p.tempo));
    let depth = p.mod_depth.value() * sweep_ceiling_ms(time);
    // One read, so one trace: the picture is this line's own excursion, not a pattern's.
    let voices = [SweepVoice {
        centre_ms: time,
        depth_scale: 1.0,
        phase_turns: 0.0,
    }];

    let picture = sweep_picture(
        &voices,
        depth,
        p.mod_rate.value(),
        p.mod_shape.value(),
        p.mod_skew.value(),
        p.mod_bias.value(),
        p.mod_jitter.value(),
        SWEEP_MAPPING,
    );

    let traces: Vec<Trace<'_>> = picture
        .rows
        .iter()
        .enumerate()
        .map(|(i, points)| Trace {
            points,
            // The first tap is the subject and the rest are context, so they fade rather
            // than compete.
            weight: 1.0 - 0.2 * i as f32,
        })
        .collect();

    scope(
        ui,
        SCOPE_SIZE,
        &traces,
        (-picture.half_ms, picture.half_ms),
        0.0,
        picture.cycle_ms,
        " ms",
    );
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MonoParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if let Some(i) = *showing {
        if !PRESETS[i].still_applies(p) {
            *showing = None;
        }
    }
    let label = showing.map(|i| PRESETS[i].name).unwrap_or("");

    ui.label("Presets");
    egui::ComboBox::from_id_salt("bitshop-mono-presets")
        .selected_text(label)
        .width(PRESET_MENU_WIDTH)
        .show_ui(ui, |ui| {
            for (i, preset) in PRESETS.iter().enumerate() {
                if ui
                    .selectable_label(*showing == Some(i), preset.name)
                    .on_hover_text(preset.note)
                    .clicked()
                {
                    preset.apply(p, setter);
                    *showing = Some(i);
                }
            }
        });
}

pub fn create(params: Arc<MonoParams>) -> Option<EguiEditor<MonoApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MonoApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("mono"),
        },
    )
}
