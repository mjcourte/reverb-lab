//! The Modulation front end: a swept delay and an allpass cascade, in that order.
//!
//! The third front end that is a chain over `dsp-core` rather than a view of
//! [`crate::BitShopLab`], and the first that carries two structures instead of one. ADR-0053
//! planned this one FDN-backed, on R73's finding that the network's chorus measures at six
//! voices and 21 cents against the stereo delay's one a side and 12.5. What that plan could
//! not reach is a phaser, and `--bin phaser` is why.
//!
//! **Two structures, because a comb is not a phaser and the figure says so.** A delay summed
//! with the dry nulls at `(2k+1)/2τ`, evenly spaced by `1/τ`: `--bin flange` reads the Flange
//! preset at 0.983 comb coherence. An allpass cascade nulls where its phase passes an odd
//! half turn, and that is `arctan` in frequency rather than linear, so its handful of
//! notches sit at ratios no delay produces — the same figure reads 0.35 to 0.42 across every
//! stage count. Neither reaches the other by tuning, which is the evidence ADR-0029 asks for
//! before a second path is allowed to exist.
//!
//! **One order, and both ends are exactly dry.** Sweep first, phase second. Setting the
//! sweep's mix to zero leaves its block out, and the cascade's depth is a sum against a dry
//! path held at unity rather than a crossfade away from one, so zero there is the input
//! bit for bit. A host wanting the other order runs two instances, which is the argument
//! ADR-0053 made for deleting the feed matrix.
//!
//! **The sweep's mix is a crossfade and the cascade's depth is not**, and the asymmetry is
//! the effects rather than an oversight. Vibrato *is* the sweep at full wet, so that control
//! has to reach a place with no dry in it. A cascade at full wet has no notches at all,
//! since the notches are the interference, so the same range there would end in silence of a
//! sort — an allpass passing everything, sounding like nothing.
//!
//! No presets. Tremolo and Micropitch carry none either: the Chorus, Flange and Dimension
//! presets in the core are `Settings` for `Engine`, and ADR-0053 says they are re-cut per
//! front end rather than re-tagged. Re-cutting them needs `PresetId` and `Surface` to say
//! what a preset means for a front end that is not a view of the engine, which no front end
//! has had to answer yet.

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::Arc;

use crate::assets;
use crate::editor::{choice, chrome, knob, knobs, section, title};
use crate::params::GAIN_SMOOTH_MS;
use crate::ModShape;
use crate::VENDOR_NAME;
use dsp_core::effects::phaser::{MAX_BREAK_HZ, MIN_BREAK_HZ};
use dsp_core::{DenormalGuard, Phaser, StereoDelay};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Modulation";

/// How small the window may be dragged. Below this the sections start to clip.
const MIN_SIZE: egui::Vec2 = egui::Vec2::new(420.0, 300.0);

/// Longest the sweep's delay line has to be, in seconds.
///
/// A modulator and not a delay: 50 ms of time plus the deepest sweep is the whole range, and
/// `StereoDelay::set_modulation` floors the depth it accepts at half the line, so the line is
/// sized for the pair rather than for the time alone.
const MAX_SWEEP_SECS: f32 = 0.2;

/// How long the sweep's dry/wet blend takes to follow the control, in milliseconds.
const MIX_SMOOTH_MS: f32 = 20.0;

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Modulation.measured_size()
}

#[derive(Params)]
pub struct ModulationParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "swtime"]
    pub sweep_time: FloatParam,
    #[id = "swdepth"]
    pub sweep_depth: FloatParam,
    #[id = "swrate"]
    pub sweep_rate: FloatParam,
    #[id = "swshape"]
    pub sweep_shape: EnumParam<ModShape>,
    #[id = "swskew"]
    pub sweep_skew: FloatParam,
    #[id = "swphase"]
    pub sweep_stereo_phase: FloatParam,
    #[id = "swfb"]
    pub sweep_feedback: FloatParam,
    #[id = "swmix"]
    pub sweep_mix: FloatParam,

    #[id = "phnotch"]
    pub phase_notches: IntParam,
    #[id = "phrate"]
    pub phase_rate: FloatParam,
    #[id = "phshape"]
    pub phase_shape: EnumParam<ModShape>,
    #[id = "phskew"]
    pub phase_skew: FloatParam,
    #[id = "phcentre"]
    pub phase_centre: FloatParam,
    #[id = "phspan"]
    pub phase_span: FloatParam,
    #[id = "phfb"]
    pub phase_feedback: FloatParam,
    #[id = "phdepth"]
    pub phase_depth: FloatParam,
    #[id = "phphase"]
    pub phase_stereo_phase: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,
}

impl Default for ModulationParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Skewed, because the three effects this reaches are crowded into the bottom of
            // the range: a flange is a millisecond or two, a chorus is ten to twenty-five,
            // and everything above that is a doubler.
            sweep_time: FloatParam::new(
                "Time",
                14.0,
                FloatRange::Skewed {
                    min: 0.5,
                    max: 50.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sweep_depth: FloatParam::new(
                "Depth",
                1.5,
                FloatRange::Skewed {
                    min: 0.0,
                    max: 8.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sweep_rate: FloatParam::new(
                "Rate",
                0.8,
                FloatRange::Skewed {
                    min: 0.02,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sweep_shape: EnumParam::new("Shape", ModShape::Sine),

            sweep_skew: FloatParam::new(
                "Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Half a turn is the two sides opposed, which is what makes a Dimension a
            // Dimension rather than a chorus: the width comes from the sides disagreeing
            // about when, so the range reaches it deliberately.
            sweep_stereo_phase: FloatParam::new(
                "Stereo",
                0.25,
                FloatRange::Linear { min: 0.0, max: 0.5 },
            )
            .with_unit(" turns")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

            // The control that turns a chorus into a flanger, and the reason it stops short
            // of unity is `StereoDelay`'s own stability bound.
            sweep_feedback: FloatParam::new(
                "Feedback",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 0.95,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Half is the deepest notch, since a null needs equal parts; full wet is vibrato,
            // which is the one place the whole range earns its top end.
            sweep_mix: FloatParam::new("Mix", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(MIX_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Notches and not stages, because notches are what is heard and because a stage
            // count has a wrong answer. Each section is a quarter turn at the break, so an
            // odd count cannot reach the half turn a null needs; exposing the pair count
            // leaves nothing to round.
            phase_notches: IntParam::new("Notches", 2, IntRange::Linear { min: 1, max: 6 }),

            phase_rate: FloatParam::new(
                "Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.02,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            phase_shape: EnumParam::new("Shape", ModShape::Triangle),

            phase_skew: FloatParam::new(
                "Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            phase_centre: FloatParam::new(
                "Centre",
                600.0,
                FloatRange::Skewed {
                    min: MIN_BREAK_HZ,
                    max: MAX_BREAK_HZ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Octaves because the sweep is geometric: a span that is right at 200 Hz is
            // inaudible at 2 kHz written in hertz.
            phase_span: FloatParam::new("Span", 4.0, FloatRange::Linear { min: 0.0, max: 8.0 })
                .with_unit(" oct")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),

            phase_feedback: FloatParam::new(
                "Feedback",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 0.875,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            phase_depth: FloatParam::new("Depth", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            phase_stereo_phase: FloatParam::new(
                "Stereo",
                0.0,
                FloatRange::Linear { min: 0.0, max: 0.5 },
            )
            .with_unit(" turns")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Linear { min: 0.0, max: 2.0 },
            )
            .with_smoother(SmoothingStyle::Linear(GAIN_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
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

pub struct BitShopModulation {
    params: Arc<ModulationParams>,
    sweep: StereoDelay,
    phase: Phaser,
    /// The input, kept so the sweep's wet can be blended against it and so the delay reads
    /// from a buffer it is not writing. Allocated in `activate` and never on the audio
    /// thread, which is `dsp-core`'s contract and holds here too.
    dry: (Vec<f32>, Vec<f32>),
    sample_rate: f32,
}

impl Default for BitShopModulation {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(ModulationParams::default()),
            sweep: StereoDelay::new(sample_rate, MAX_SWEEP_SECS),
            phase: Phaser::new(sample_rate),
            dry: (Vec::new(), Vec::new()),
            sample_rate,
        }
    }
}

impl Plugin for BitShopModulation {
    const NAME: &'static str = TITLE;
    const VENDOR: &'static str = VENDOR_NAME;
    const URL: &'static str = env!("CARGO_PKG_HOMEPAGE");
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = EguiEditor<ModulationApp>;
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
        self.sweep
            .set_sample_rate(buffer_config.sample_rate, MAX_SWEEP_SECS);
        self.phase.prepare(buffer_config.sample_rate);
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.dry.0.resize(max_block, 0.0);
        self.dry.1.resize(max_block, 0.0);
        true
    }

    fn reset(&mut self) {
        self.sweep.clear();
        // Snapped rather than glided: the delay eases to a new time over tens of
        // milliseconds, which is right for a knob and wrong for the first block after a
        // transport jump, where it would be heard as a pitch dive into the patch.
        self.sweep.snap_times();
        self.phase.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        let time = p.sweep_time.value();
        self.sweep.set_times_ms(time, time);
        self.sweep.set_feedback(p.sweep_feedback.value());
        self.sweep.set_modulation(
            p.sweep_depth.value(),
            p.sweep_rate.value(),
            p.sweep_shape.value().to_core(),
            p.sweep_stereo_phase.value(),
        );
        self.sweep.set_mod_skew(p.sweep_skew.value());

        // Set once per block, as `Micropitch::set_mix` is in its own front end. Depth is a
        // knob rather than a swept control, so what a block boundary costs it is a step the
        // size of one gesture's worth of movement.
        self.phase
            .set_stages(2 * p.phase_notches.value().max(0) as usize);
        self.phase.set_rate(p.phase_rate.value());
        self.phase.set_shape(p.phase_shape.value().to_core());
        self.phase.set_skew(p.phase_skew.value());
        self.phase
            .set_sweep(p.phase_centre.value(), p.phase_span.value());
        self.phase.set_feedback(p.phase_feedback.value());
        self.phase.set_depth(p.phase_depth.value());
        self.phase.set_stereo_phase(p.phase_stereo_phase.value());

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);
        self.sweep
            .process(&self.dry.0[..n], &self.dry.1[..n], left, right);

        for k in 0..n {
            let mix = p.sweep_mix.smoothed.next();
            left[k] = self.dry.0[k] * (1.0 - mix) + left[k] * mix;
            right[k] = self.dry.1[k] * (1.0 - mix) + right[k] * mix;
        }

        self.phase.process_in_place(left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopModulation {
    const CLAP_ID: &'static str = "dev.bitshop.modulation";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Chorus, vibrato and flange over one swept delay, and a phaser beside them");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Chorus,
        ClapFeature::Flanger,
    ];
}

impl Vst3Plugin for BitShopModulation {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopModulatn1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct ModulationApp {
    params: Arc<ModulationParams>,
    /// Held rather than rebuilt per frame: see [`assets::Background`].
    background: assets::Background,
    gui: Option<GuiContext>,
}

impl NiceEguiApp for ModulationApp {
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
        panel(ui, &self.params, &gui.param_setter(), &mut self.background);
    }
}

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &ModulationParams,
    setter: &ParamSetter,
    background: &mut assets::Background,
) -> egui::Vec2 {
    chrome(ui, "bitshop-modulation", MIN_SIZE, background, |ui| {
        title(ui, TITLE);
        // Side by side rather than stacked. The two blocks are independent — either one
        // set to zero leaves the other alone — so reading them as a pair is truthful, and
        // stacking three sections gave a window twice as tall as it was wide.
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                section(ui, "Sweep", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Time", &p.sweep_time, setter);
                        knob(ui, "Depth", &p.sweep_depth, setter);
                        knob(ui, "Rate", &p.sweep_rate, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Skew", &p.sweep_skew, setter);
                        knob(ui, "Stereo", &p.sweep_stereo_phase, setter);
                        knob(ui, "Feedback", &p.sweep_feedback, setter);
                    });
                    knob(ui, "Mix", &p.sweep_mix, setter);
                    choice(ui, "Shape", &p.sweep_shape, setter);
                });

                section(ui, "Output", None, |ui| {
                    knob(ui, "Out Gain", &p.output_gain, setter);
                });
            });

            ui.vertical(|ui| {
                section(ui, "Phase", None, |ui| {
                    knobs(ui, |ui| {
                        knob(ui, "Notches", &p.phase_notches, setter);
                        knob(ui, "Centre", &p.phase_centre, setter);
                        knob(ui, "Span", &p.phase_span, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Rate", &p.phase_rate, setter);
                        knob(ui, "Skew", &p.phase_skew, setter);
                        knob(ui, "Stereo", &p.phase_stereo_phase, setter);
                    });
                    knobs(ui, |ui| {
                        knob(ui, "Feedback", &p.phase_feedback, setter);
                        knob(ui, "Depth", &p.phase_depth, setter);
                    });
                    choice(ui, "Shape", &p.phase_shape, setter);
                });
            });
        });
    })
}

pub fn create(params: Arc<ModulationParams>) -> Option<EguiEditor<ModulationApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(440.0, 320.0)),
        ),
        ModulationApp {
            params,
            gui: None,
            background: assets::Background::default(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The front end carries the two modulators' parameters and none of the engine's.
    #[test]
    fn the_modulation_front_end_owns_only_what_it_uses() {
        let params = ModulationParams::default();
        let ids: Vec<String> = Params::param_map(&params)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        let mut expected = vec![
            "swtime", "swdepth", "swrate", "swshape", "swskew", "swphase", "swfb", "swmix",
            "phnotch", "phrate", "phshape", "phskew", "phcentre", "phspan", "phfb", "phdepth",
            "phphase", "outgain",
        ];
        expected.sort_unstable();
        let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, expected, "the modulation front end's parameters");
    }

    /// Notches and not stages, so there is no setting that cannot make a null.
    ///
    /// The control's own range is the guard: every value it can take doubles to an even
    /// stage count inside the component's own bounds, so `Phaser::set_stages` never has to
    /// round anything this front end asks for.
    #[test]
    fn every_notch_count_the_panel_offers_is_a_stage_count_the_cascade_keeps() {
        let p = ModulationParams::default();
        let mut phaser = Phaser::new(48_000.0);
        for notches in 1..=6 {
            phaser.set_stages(2 * notches);
            assert_eq!(phaser.stages(), 2 * notches, "{notches} notches");
        }
        assert_eq!(p.phase_notches.default_plain_value(), 2);
    }

    /// Both ends of the chain have a setting that is the input and nothing else, which is
    /// what lets one plugin carry two structures without either being in the way.
    #[test]
    fn each_block_has_an_off_and_it_is_the_default_range_reaching_zero() {
        let p = ModulationParams::default();
        assert_eq!(
            p.sweep_mix.preview_plain(0.0),
            0.0,
            "the sweep cannot be left out"
        );
        assert_eq!(
            p.phase_depth.preview_plain(0.0),
            0.0,
            "the cascade cannot be left out"
        );
    }
}
