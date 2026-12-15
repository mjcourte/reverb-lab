//! The Tremolo front end: the component, the dry, and nothing else (ADR-0053).
//!
//! The first front end that is **not** a view of [`crate::BitShopLab`]. ADR-0053 settles
//! that a front end is a chain over `dsp-core` rather than a view of `Engine`, and this
//! is what that means in practice: a [`dsp_core::Tremolo`], a dry path to blend it
//! against, and an output gain. No FDN, no stereo delay, no feed matrix, and no parameters
//! for any of them — a view of `Engine` showing only the tremolo would still carry all of
//! it, because the tremolo is an insert in that chain rather than the whole of one.
//!
//! What it demonstrates beyond itself is that one crate exports several plugins:
//! `nice_export_clap!` and `nice_export_vst3!` take one or more plugin types, so the suite
//! is one bundle and one build rather than a fork per product. The identities have to be
//! distinct and permanent, which is the only part a host will not forgive.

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
use crate::ModShape;
use crate::VENDOR_NAME;
use dsp_core::{DenormalGuard, Tremolo};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Tremolo";

/// How small the window may be dragged. Below this the two sections start to clip.
const MIN_SIZE: egui::Vec2 = egui::Vec2::new(360.0, 240.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Tremolo.measured_size()
}

/// How long the dry/wet blend takes to follow the control, in milliseconds.
const MIX_SMOOTH_MS: f32 = 20.0;

#[derive(Params)]
pub struct TremoloParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "shape"]
    pub shape: EnumParam<ModShape>,
    #[id = "phase"]
    pub stereo_phase: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,
}

impl Default for TremoloParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Skewed, because the musically useful half of a tremolo's range is the slow
            // half and a linear control spends most of its travel above it.
            rate: FloatParam::new(
                "Trem Rate",
                4.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            depth: FloatParam::new("Trem Depth", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            shape: EnumParam::new("Trem Shape", ModShape::Sine),

            // Half a turn is the two channels in opposition, which is an auto-pan rather
            // than a tremolo: the same control reaching a different effect, so the range
            // goes all the way there deliberately.
            stereo_phase: FloatParam::new(
                "Trem Phase",
                0.0,
                FloatRange::Linear { min: 0.0, max: 0.5 },
            )
            .with_unit(" turns")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

            mix: FloatParam::new("Trem Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(MIX_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Out Gain",
                1.0,
                FloatRange::Linear { min: 0.0, max: 2.0 },
            )
            .with_smoother(SmoothingStyle::Linear(MIX_SMOOTH_MS))
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }
}

pub fn default_state() -> Arc<EguiEditorState> {
    // While a panel is being measured the window size is the number being computed, so
    // it cannot be asked for here. Any size will do then: the editor state does not move
    // a control.
    let (w, h) = if crate::editor::measuring() {
        (MIN_SIZE.x as u32, MIN_SIZE.y as u32)
    } else {
        size()
    };
    EguiEditorState::from_size(LogicalSize::new(w as f64, h as f64), 1.0)
}

pub struct BitShopTremolo {
    params: Arc<TremoloParams>,
    tremolo: Tremolo,
    /// The dry, kept so the wet can be blended against it. Allocated in `activate` and
    /// never on the audio thread, which is `dsp-core`'s contract and holds here too
    /// even though the buffers are this crate's.
    dry: (Vec<f32>, Vec<f32>),
    sample_rate: f32,
}

impl Default for BitShopTremolo {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(TremoloParams::default()),
            tremolo: Tremolo::new(sample_rate),
            dry: (Vec::new(), Vec::new()),
            sample_rate,
        }
    }
}

impl Plugin for BitShopTremolo {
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

    type Editor = EguiEditor<TremoloApp>;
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
        self.tremolo.prepare(buffer_config.sample_rate);
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.dry.0.resize(max_block, 0.0);
        self.dry.1.resize(max_block, 0.0);
        true
    }

    fn reset(&mut self) {
        self.tremolo.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        // The same refusal the FDN front end makes, for the same reason: a block over the
        // negotiated maximum is a host bug, and indexing past the end on the audio thread
        // would take the DAW with it.
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        self.tremolo.set_rate(p.rate.value());
        self.tremolo.set_depth(p.depth.value());
        self.tremolo.set_shape(p.shape.value().to_core());
        self.tremolo.set_stereo_phase(p.stereo_phase.value());

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);

        self.tremolo.process_in_place(left, right);

        for k in 0..n {
            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (self.dry.0[k] * (1.0 - mix) + left[k] * mix) * gain;
            right[k] = (self.dry.1[k] * (1.0 - mix) + right[k] * mix) * gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopTremolo {
    const CLAP_ID: &'static str = "dev.bitshop.tremolo";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Stereo tremolo and auto-pan");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Tremolo,
    ];
}

impl Vst3Plugin for BitShopTremolo {
    // Exactly 16 bytes and stable forever: it is how a host finds this plugin inside saved
    // projects, and it must differ from every other plugin this crate exports.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopTremolo01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct TremoloApp {
    params: Arc<TremoloParams>,
    /// Held rather than rebuilt per frame: see [`assets::Background`].
    background: assets::Background,
    gui: Option<GuiContext>,
}

impl NiceEguiApp for TremoloApp {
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

/// The panel itself, taking only what it draws from.
///
/// Separate from `ui` for the reason `editor::layout` is: `ui` is handed a
/// `baseview::Frame`, which wraps a live window and cannot be built off one, so a panel
/// that is reachable without a host has to be reachable without that argument. This is what
/// `cargo xtask render` and the glyph test run — the panel that ships, not a copy of it.
pub fn panel(
    ui: &mut egui::Ui,
    p: &TremoloParams,
    setter: &ParamSetter,
    background: &mut assets::Background,
) -> egui::Vec2 {
    chrome(ui, "bitshop-tremolo", MIN_SIZE, background, |ui| {
        title(ui, TITLE);
        section(ui, "Tremolo", None, |ui| {
            knobs(ui, |ui| {
                knob(ui, "Rate", &p.rate, setter);
                knob(ui, "Depth", &p.depth, setter);
                knob(ui, "Stereo", &p.stereo_phase, setter);
            });
            choice(ui, "Shape", &p.shape, setter);
        });
        section(ui, "Output", None, |ui| {
            knobs(ui, |ui| {
                knob(ui, "Mix", &p.mix, setter);
                knob(ui, "Out Gain", &p.output_gain, setter);
            });
        });
    })
}

pub fn create(params: Arc<TremoloParams>) -> Option<EguiEditor<TremoloApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(360.0, 220.0)),
        ),
        TremoloApp {
            params,
            gui: None,
            background: assets::Background::default(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tremolo front end carries the tremolo's parameters and none of the engine's.
    ///
    /// This is ADR-0053's claim that a front end is a chain over the core rather than a
    /// view of `Engine`, made checkable: a view would have brought the FDN's parameters
    /// with it whether or not the panel drew them.
    #[test]
    fn the_tremolo_front_end_owns_only_what_it_uses() {
        let params = TremoloParams::default();
        let ids: Vec<String> = Params::param_map(&params)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        let mut expected = vec!["rate", "depth", "shape", "phase", "mix", "outgain"];
        expected.sort_unstable();
        let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, expected, "the tremolo front end's parameters");
    }
}
