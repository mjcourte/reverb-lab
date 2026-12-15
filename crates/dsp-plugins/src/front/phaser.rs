//! The Phaser front end: an allpass cascade and nothing else.
//!
//! Split out of Modulation, which carried it beside a swept delay. ADR-0056 established
//! that the two are different structures — a comb nulls at `(2k+1)/2tau`, evenly spaced,
//! and an allpass cascade nulls where its phase passes an odd half turn, which is `arctan`
//! in frequency and so at ratios no delay produces; `--bin phaser` reads 0.35 to 0.42 comb
//! coherence against the Flange preset's 0.983, and neither reaches the other by tuning.
//! Carrying both in one plugin was the consequence of that finding. Giving each its own is
//! the consequence of the next one: the swept delay grew the controls a chorus actually
//! needs — voices, bias, jitter, a shape axis — and a panel holding all of that beside a
//! cascade is two instruments sharing a window rather than one instrument.
//!
//! **Nothing here is new.** The parameters keep their ids, their ranges and their
//! defaults, so a patch written against Modulation's Phase section reads back identically
//! here. What changed is which plugin owns them, and that is a host-contract change: the
//! ids are the same but the class id is not, so a saved session reaching for Modulation
//! does not find this. That is the cost of the split and the reason it is recorded.
//!
//! **Notches and not stages.** Each allpass section is a quarter turn at its break
//! frequency, so a null needs two of them; exposing the pair count leaves nothing to
//! round, and `every_notch_count_the_panel_offers_is_a_stage_count_the_cascade_keeps`
//! stands over it.
//!
//! **Depth is a sum against a dry path held at unity**, not a crossfade away from one. A
//! cascade at full wet has no notches at all, since the notches *are* the interference
//! between the cascade and the dry — so a crossfade's far end would be an allpass passing
//! everything, which sounds like nothing. Zero depth is therefore the input bit for bit,
//! and full depth is the deepest notch rather than the absence of one.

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
use dsp_core::{DenormalGuard, Phaser};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Phaser";

/// How small the window may be dragged. Below this the sections start to clip.
const MIN_SIZE: egui::Vec2 = egui::Vec2::new(320.0, 300.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Phaser.measured_size()
}

#[derive(Params)]
pub struct PhaserParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "phnotch"]
    pub notches: IntParam,
    #[id = "phrate"]
    pub rate: FloatParam,
    #[id = "phshape"]
    pub shape: EnumParam<ModShape>,
    #[id = "phskew"]
    pub skew: FloatParam,
    #[id = "phcentre"]
    pub centre: FloatParam,
    #[id = "phspan"]
    pub span: FloatParam,
    #[id = "phfb"]
    pub feedback: FloatParam,
    #[id = "phdepth"]
    pub depth: FloatParam,
    #[id = "phphase"]
    pub stereo_phase: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,
}

impl Default for PhaserParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Notches and not stages, because notches are what is heard and because a
            // stage count has a wrong answer. Each section is a quarter turn at the
            // break, so an odd count cannot reach the half turn a null needs; exposing
            // the pair count leaves nothing to round.
            notches: IntParam::new("Notches", 2, IntRange::Linear { min: 1, max: 6 }),

            rate: FloatParam::new(
                "Notch Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.02,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            shape: EnumParam::new("Notch Shape", ModShape::Triangle),

            skew: FloatParam::new(
                "Notch Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            centre: FloatParam::new(
                "Notch Centre",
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
            span: FloatParam::new("Notch Span", 4.0, FloatRange::Linear { min: 0.0, max: 8.0 })
                .with_unit(" oct")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),

            feedback: FloatParam::new(
                "Notch Feedback",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 0.875,
                },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            depth: FloatParam::new(
                "Notch Depth",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            stereo_phase: FloatParam::new(
                "Notch Phase",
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

pub struct BitShopPhaser {
    params: Arc<PhaserParams>,
    phase: Phaser,
}

impl Default for BitShopPhaser {
    fn default() -> Self {
        Self {
            params: Arc::new(PhaserParams::default()),
            phase: Phaser::new(48_000.0),
        }
    }
}

impl Plugin for BitShopPhaser {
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

    type Editor = EguiEditor<PhaserApp>;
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
        self.phase.prepare(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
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
        let p = Arc::clone(&self.params);

        // Set once per block, as `Micropitch::set_mix` is in its own front end. Depth is a
        // knob rather than a swept control, so what a block boundary costs it is a step
        // the size of one gesture's worth of movement.
        self.phase.set_stages(2 * p.notches.value().max(0) as usize);
        self.phase.set_rate(p.rate.value());
        self.phase.set_shape(p.shape.value().to_core());
        self.phase.set_skew(p.skew.value());
        self.phase.set_sweep(p.centre.value(), p.span.value());
        self.phase.set_feedback(p.feedback.value());
        self.phase.set_depth(p.depth.value());
        self.phase.set_stereo_phase(p.stereo_phase.value());

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.phase.process_in_place(left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopPhaser {
    const CLAP_ID: &'static str = "dev.bitshop.phaser";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("An allpass cascade, whose notches sit where no delay can put them");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::PhaseVocoder,
    ];
}

impl Vst3Plugin for BitShopPhaser {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopPhaser001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct PhaserApp {
    params: Arc<PhaserParams>,
    /// Held rather than rebuilt per frame: see [`assets::Background`].
    background: assets::Background,
    gui: Option<GuiContext>,
}

impl NiceEguiApp for PhaserApp {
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
    p: &PhaserParams,
    setter: &ParamSetter,
    background: &mut assets::Background,
) -> egui::Vec2 {
    chrome(ui, "bitshop-phaser", MIN_SIZE, background, |ui| {
        title(ui, TITLE);
        section(ui, "Phase", None, |ui| {
            knobs(ui, |ui| {
                knob(ui, "Notches", &p.notches, setter);
                knob(ui, "Centre", &p.centre, setter);
                knob(ui, "Span", &p.span, setter);
            });
            knobs(ui, |ui| {
                knob(ui, "Rate", &p.rate, setter);
                knob(ui, "Skew", &p.skew, setter);
                knob(ui, "Stereo", &p.stereo_phase, setter);
            });
            knobs(ui, |ui| {
                knob(ui, "Feedback", &p.feedback, setter);
                knob(ui, "Depth", &p.depth, setter);
            });
            choice(ui, "Shape", &p.shape, setter);
        });

        section(ui, "Output", None, |ui| {
            knob(ui, "Out Gain", &p.output_gain, setter);
        });
    })
}

pub fn create(params: Arc<PhaserParams>) -> Option<EguiEditor<PhaserApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(340.0, 320.0)),
        ),
        PhaserApp {
            params,
            gui: None,
            background: assets::Background::default(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The front end carries the cascade's parameters and none of the sweep's. The ids are
    /// the ones Modulation's Phase section had, deliberately: the controls did not change,
    /// only which plugin owns them.
    #[test]
    fn the_phaser_front_end_owns_only_what_it_uses() {
        let params = PhaserParams::default();
        let ids: Vec<String> = Params::param_map(&params)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        let mut expected = vec![
            "phnotch", "phrate", "phshape", "phskew", "phcentre", "phspan", "phfb", "phdepth",
            "phphase", "outgain",
        ];
        expected.sort_unstable();
        let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, expected, "the phaser front end's parameters");
    }

    /// Notches and not stages, so there is no setting that cannot make a null.
    ///
    /// The control's own range is the guard: every value it can take doubles to an even
    /// stage count inside the component's own bounds, so `Phaser::set_stages` never has to
    /// round anything this front end asks for.
    #[test]
    fn every_notch_count_the_panel_offers_is_a_stage_count_the_cascade_keeps() {
        let p = PhaserParams::default();
        let mut phaser = Phaser::new(48_000.0);
        for notches in 1..=6 {
            phaser.set_stages(2 * notches);
            assert_eq!(phaser.stages(), 2 * notches, "{notches} notches");
        }
        assert_eq!(p.notches.default_plain_value(), 2);
    }

    /// Zero depth is the input and nothing else, which is what lets the cascade sit in a
    /// chain without being in the way.
    #[test]
    fn the_cascade_has_an_off_and_it_is_the_range_reaching_zero() {
        let p = PhaserParams::default();
        assert_eq!(p.depth.preview_plain(0.0), 0.0);
    }
}
