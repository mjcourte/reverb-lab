//! The Mega Delay front end: two tap engines, side by side.
//!
//! What it is and why it is shaped this way: `README.md`.
//!
//! **Two of the Multitap, not one widened.** The obvious way to a bigger delay is to open
//! the one engine up — two times and eight taps on the structure that already has two
//! lines. That route is closed, and `../README.md` is why: a tap reads on each of the stereo
//! delay's lines while its image is one point, so the moment the two times differ every tap
//! arrives twice from one place and the layout smears. Widening the engine makes the grid
//! mean less, however many rows it grows.
//!
//! Duplicating it does not. Each engine here holds **one** time, so each grid stays
//! unambiguous in exactly the way the Multitap's is, and the two patterns are independent
//! because they are two patterns and not one mechanism asked to carry both. What that buys
//! is the thing neither other delay can say: a figure at one time against a figure at
//! another, four taps each, both of them placed rather than averaged.
//!
//! **This is a duplicated path, which the project treats as a last resort.** The stance is
//! in the project's `README.md` and ADR-0029 asks a mode to point at a structural
//! obstruction rather than a convenience. The obstruction is measured, and the alternative
//! is a grid whose positions stop being positions. `../README.md` carries the argument.
//!
//! Nothing here is a second copy of the Multitap's code. [`TapEngine`] is its parameter
//! group, with its resolve and its panel drawers beside it; this plugin nests the group
//! twice and calls each of those twice.

pub(crate) mod help;
mod presets;
#[cfg(test)]
mod tests;

pub use presets::{Preset, PRESETS};

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::atomic::AtomicU32;
use std::sync::Arc;

use crate::editor::{
    chrome, knob, knob_enabled, knobs, picker, section, title, user_bank_row, UserBank,
};
use crate::front::multitap::{
    engine_line, engine_medium, engine_mod, engine_taps, publish_engine_time, tap_engine_setting,
    TapCross, TapEngine, TapMedium, TapSweep, MAX_DELAY_SECS,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{host_tempo, set_host_tempo, InputMode, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::dynamics::follower::Dynamics;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::{Biquad, DenormalGuard, StereoDelay};

const TITLE: &str = "BitShop Mega Delay";

/// Tall, because two engines stack and each one's grid is six rows. The natural height is
/// most of two thousand points; this is the floor a host may shrink it to, not the size it
/// opens at.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(860.0, 900.0);

const LEVEL_SMOOTH_MS: f32 = 20.0;

#[derive(Params)]
pub struct MegaParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "ginput"]
    pub input: EnumParam<InputMode>,

    /// The two engines, each the Multitap's own parameter group.
    ///
    /// Prefixed, so `a` and `b` get distinct ids from one declaration; the Multitap nests
    /// the same group without a prefix and keeps the ids it shipped with (`../README.md`).
    #[nested(id_prefix = "a", group = "Engine A")]
    pub a: TapEngine,

    #[nested(id_prefix = "b", group = "Engine B")]
    pub b: TapEngine,

    /// One medium and one sweep across both engines, nested without a prefix.
    ///
    /// The engines are split over tap *times*: a grid needs its own time or every
    /// tap arrives twice from one point in the image. It says nothing about what the
    /// repeats are made of, and two engines through one tape machine is an ordinary
    /// patch. Damping and Diffusion stayed on the line for the case this does not
    /// cover: `Near and Far` is a bright figure in front of a dark one, and that is a
    /// damping cutoff rather than a device.
    /// Where each engine's taps send, across to the other one.
    #[nested(id_prefix = "a", group = "Engine A")]
    pub a_cross: TapCross,
    #[nested(id_prefix = "b", group = "Engine B")]
    pub b_cross: TapCross,

    #[nested]
    pub medium: TapMedium,
    #[nested]
    pub sweep: TapSweep,

    // ---- Balance ----
    #[id = "glvla"]
    pub level_a: FloatParam,
    #[id = "glvlb"]
    pub level_b: FloatParam,

    // ---- Ducking ----
    #[id = "gduckamt"]
    pub duck_amount: FloatParam,
    #[id = "gduckthr"]
    pub duck_threshold: FloatParam,
    #[id = "gduckrel"]
    pub duck_release: FloatParam,

    // ---- Output ----
    #[id = "gposthp"]
    pub post_highpass: FloatParam,
    #[id = "gpostlp"]
    pub post_lowpass: FloatParam,
    #[id = "gmix"]
    pub mix: FloatParam,
    #[id = "goutgain"]
    pub output_gain: FloatParam,

    /// The host's tempo, shared back so the panel reads the same one `process` played.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

impl Default for MegaParams {
    fn default() -> Self {
        let a = TapEngine::new(Arc::new(AtomicU32::new(300.0f32.to_bits())));
        let b = TapEngine::new(Arc::new(AtomicU32::new(300.0f32.to_bits())));

        Self {
            editor_state: default_state(),
            input: EnumParam::new("Input", InputMode::Mono),
            a,
            b,
            a_cross: TapCross::default(),
            b_cross: TapCross::default(),
            medium: TapMedium::default(),
            sweep: TapSweep::default(),

            level_a: FloatParam::new(
                "Engine A Level",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            level_b: FloatParam::new(
                "Engine B Level",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(1))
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
                20.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 2_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            post_lowpass: FloatParam::new(
                "Wet Low-pass",
                20_000.0,
                FloatRange::Skewed {
                    min: 1_000.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            mix: FloatParam::new("Mix", 0.35, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(LEVEL_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(1))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 2.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
        }
    }
}

pub struct BitShopMega {
    params: Arc<MegaParams>,
    delays: [StereoDelay; 2],
    duck: Dynamics,
    fed: (Vec<f32>, Vec<f32>),
    dry: (Vec<f32>, Vec<f32>),
    /// Engine B's wet, which cannot be written into the output buffer A already holds.
    wet_b: (Vec<f32>, Vec<f32>),
    /// The feedback share each engine routed to the other, and where the next block's
    /// goes. Double-buffered: both engines read the pair the previous block wrote, so a
    /// write must not land on a buffer the other has yet to read.
    cross_a: (Vec<f32>, Vec<f32>),
    cross_b: (Vec<f32>, Vec<f32>),
    next_a: (Vec<f32>, Vec<f32>),
    next_b: (Vec<f32>, Vec<f32>),
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopMega {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: Arc::new(MegaParams::default()),
            delays: [
                StereoDelay::new(sample_rate, MAX_DELAY_SECS),
                StereoDelay::new(sample_rate, MAX_DELAY_SECS),
            ],
            duck: Dynamics::new(sample_rate),
            fed: (Vec::new(), Vec::new()),
            dry: (Vec::new(), Vec::new()),
            wet_b: (Vec::new(), Vec::new()),
            cross_a: (Vec::new(), Vec::new()),
            cross_b: (Vec::new(), Vec::new()),
            next_a: (Vec::new(), Vec::new()),
            next_b: (Vec::new(), Vec::new()),
            post_hp: [Biquad::default(), Biquad::default()],
            post_lp: [Biquad::default(), Biquad::default()],
            post_hp_hz: f32::NAN,
            post_lp_hz: f32::NAN,
            sample_rate,
        }
    }
}

impl Plugin for BitShopMega {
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

    type Editor = EguiEditor<MegaApp>;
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
        for d in &mut self.delays {
            d.set_sample_rate(self.sample_rate, MAX_DELAY_SECS);
        }
        self.duck.prepare(self.sample_rate);
        let n = (buffer_config.max_buffer_size as usize).max(1);
        for buf in [
            &mut self.fed.0,
            &mut self.fed.1,
            &mut self.dry.0,
            &mut self.dry.1,
            &mut self.wet_b.0,
            &mut self.wet_b.1,
            &mut self.cross_a.0,
            &mut self.cross_a.1,
            &mut self.cross_b.0,
            &mut self.cross_b.1,
            &mut self.next_a.0,
            &mut self.next_a.1,
            &mut self.next_b.0,
            &mut self.next_b.1,
        ] {
            buf.resize(n, 0.0);
        }
        true
    }

    fn reset(&mut self) {
        for d in &mut self.delays {
            d.clear();
        }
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
        let bpm = host_tempo(&p.tempo);
        publish_engine_time(&p.a, bpm);
        publish_engine_time(&p.b, bpm);

        let channels = p.input.value().to_core();
        tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), bpm)
            .apply_to(&mut self.delays[0]);
        tap_engine_setting(&p.b, &p.medium, &p.sweep, Some(&p.b_cross), bpm)
            .apply_to(&mut self.delays[1]);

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

        // Both engines read the same feed: parallel, because a figure against a figure is
        // the point and a chain would make B a treatment of A.
        //
        // What they do share is a feedback share. Each tap's Cross is weighed in the same
        // sum as its Send, so what crosses is taken out of what circulates here rather
        // than added on top, and it joins the other engine's feedback write rather than
        // its input. The pair is then one two-line matrix whose column sums are still
        // Feedback, which is why no setting of these eight knobs can run away on its own
        // (`dsp-core/src/primitives/multitap/README.md`).
        //
        // The buses are a block old. A sample-accurate exchange would need the two engines
        // to be one object, and that object is the network this project already has — which
        // is the generalisation, not this.
        // Double-buffered because each engine reads what the *other* wrote last block, so
        // the first engine's write must not land on the buffer the second has yet to read.
        self.delays[0].process_crossed(
            &self.fed.0[..n],
            &self.fed.1[..n],
            Some((&self.cross_b.0[..n], &self.cross_b.1[..n])),
            left,
            right,
            Some((&mut self.next_a.0[..n], &mut self.next_a.1[..n])),
        );
        self.delays[1].process_crossed(
            &self.fed.0[..n],
            &self.fed.1[..n],
            Some((&self.cross_a.0[..n], &self.cross_a.1[..n])),
            &mut self.wet_b.0[..n],
            &mut self.wet_b.1[..n],
            Some((&mut self.next_b.0[..n], &mut self.next_b.1[..n])),
        );
        std::mem::swap(&mut self.cross_a, &mut self.next_a);
        std::mem::swap(&mut self.cross_b, &mut self.next_b);

        for k in 0..n {
            let (ga, gb) = (p.level_a.smoothed.next(), p.level_b.smoothed.next());
            let (mut wl, mut wr) = (
                left[k] * ga + self.wet_b.0[k] * gb,
                right[k] * ga + self.wet_b.1[k] * gb,
            );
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

impl ClapPlugin for BitShopMega {
    const CLAP_ID: &'static str = "dev.bitshop.mega";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Two tap engines in parallel, each with its own time and its own grid");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopMega {
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMegaDelay";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

pub struct MegaApp {
    params: Arc<MegaParams>,
    gui: Option<GuiContext>,
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source
    /// and so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for MegaApp {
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
    p: &MegaParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    let bpm = host_tempo(&p.tempo);
    publish_engine_time(&p.a, bpm);
    publish_engine_time(&p.b, bpm);

    chrome(ui, "bitshop-mega", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
            picker(ui, "Input", &p.input, setter);
        });

        ui.vertical(|ui| {
            // Everything the plugin has one of, before either engine: the two levels that
            // balance them, the ducker they share and the output they land in.
            ui.horizontal_top(|ui| {
                section(ui, "Balance", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "A Level", &p.level_a, setter);
                        knob(ui, "B Level", &p.level_b, setter);
                    });
                });

                section(ui, "Ducking", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Duck", &p.duck_amount, setter);
                        let ducking = p.duck_amount.value() > 0.0;
                        knob_enabled(ui, "Threshold", &p.duck_threshold, setter, ducking);
                        knob_enabled(ui, "Release", &p.duck_release, setter, ducking);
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

            // One block per engine: its line and its grid, which is all that is left once
            // the shared boxes have gone. A label above each rather than a tab, because
            // both grids are the patch and a patch half of which is behind a tab is one
            // nobody can read at a glance.
            ui.add_space(SECTION_GAP);
            ui.horizontal_top(|ui| {
                // Each engine's grid names the two sends for where they land, so the
                // far one reads as "into the other engine" rather than as a second
                // amount of the same thing.
                // The two line boxes stacked in a column of their own, with the two tap
                // grids beside it. Line-above-grid put each engine's line controls on top
                // of a six-row grid, so the panel stood as tall as both together and
                // wanted 1404 points of screen. A line box is three knob rows against the
                // grid's six, so stacking the two of them comes to the grid's own height
                // and the column costs nothing below it.
                ui.vertical(|ui| {
                    for (label, e) in [("Engine A", &p.a), ("Engine B", &p.b)] {
                        engine_line(ui, label, e, setter);
                    }
                });

                // Each engine's grid names the two sends for where they land, so the far
                // one reads as "into the other engine" rather than as a second amount of
                // the same thing.
                for (label, e, near, far, cross) in [
                    ("A Taps", &p.a, "A", "B", &p.a_cross),
                    ("B Taps", &p.b, "B", "A", &p.b_cross),
                ] {
                    engine_taps(ui, label, e, Some((near, far, cross)), setter);
                }

                // The medium and the sweep are shared, so they are drawn once rather than
                // inside each engine, which would say the two had their own. They sit in
                // a third column beside the engines rather than in a row above them: a
                // tap grid is six knob rows deep and the shared boxes are not, so above
                // the engines they cost the panel their full height and beside them they
                // cost it nothing.
                ui.vertical(|ui| {
                    engine_medium(ui, &p.medium, setter);
                    engine_mod(ui, &p.a, &p.sweep, setter, bpm);
                });
            });
        });
    })
}

/// The space between the two engine blocks, so they read as two and not as one tall one.
const SECTION_GAP: f32 = 6.0;

/// As wide as the Multitap's, so the two plugins' headers line up.
const PRESET_MENU_WIDTH: f32 = 4.0 * crate::editor::KNOB_WIDTH;

fn preset_row(
    ui: &mut egui::Ui,
    p: &MegaParams,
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
    egui::ComboBox::from_id_salt("bitshop-mega-presets")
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

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Mega.measured_size()
}

/// The editor state this front end opens with.
///
/// Its own, not `crate::editor::default_state`, which is the Lab's window: this panel
/// was opening at 1672 by 1080 when it wanted 1192 by 1404 — wider than it needs and
/// shorter, so the bottom of the tap grids was cut off and the frame fought the content.
pub fn default_state() -> Arc<EguiEditorState> {
    // While a panel is being measured the window size is the number being computed, so it
    // cannot be asked for here. Any size will do then: the editor state does not move a
    // control.
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub fn create(params: Arc<MegaParams>) -> Option<EguiEditor<MegaApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MegaApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("mega"),
        },
    )
}
