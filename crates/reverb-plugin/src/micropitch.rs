//! The Micropitch front end: the detuner and nothing else (ADR-0053).
//!
//! The second front end that is a chain over `dsp-core` rather than a view of
//! [`crate::ReverbLab`], and the one that could not have been a view at all. `--bin
//! micropitch` measured why: inside `Engine` the detuner sits on the summed wet bus —
//! `trem + delay + late` — and the dry is the one path the inserts never touch, so with
//! nothing feeding that bus it reads -232.9 dB however wide its own mix is set. A view of
//! the engine showing only the detuner would have had no signal path. A chain over
//! [`dsp_core::Micropitch`] has one by construction, because the component takes its
//! input directly.
//!
//! **Three parameters, and the mix is the component's own.** The detuner already blends the
//! detuned signal against the dry — that is what `set_mix` means — so a second dry/wet here
//! would be two controls over one path, which `Levels::input_to_out` in the engine is
//! already a standing question about. One control, and it is the component's.
//!
//! The 12 and 18 ms delays that the Micropitch *preset* also set are not here, and that is
//! deliberate rather than an omission. The same measurement showed a level 1 ms carrier
//! reaching -7.7 dB of width against the shipped preset's -7.8: the offset is a delay's
//! flavour, not the effect, so it stays with the delay front end and the detune comes here.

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
use crate::editor::{chrome, knob, knobs, section, title};
use crate::VENDOR_NAME;
use dsp_core::effects::micropitch::MAX_CENTS;
use dsp_core::{DenormalGuard, Micropitch};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Micropitch";

/// How small the window may be dragged. Below this the three knobs start to clip.
const MIN_SIZE: egui::Vec2 = egui::Vec2::new(300.0, 160.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Micropitch.measured_size()
}

/// How long the output gain takes to follow the control, in milliseconds.
const GAIN_SMOOTH_MS: f32 = 20.0;

#[derive(Params)]
pub struct MicropitchParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "cents"]
    pub cents: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,
}

impl Default for MicropitchParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Nine cents is the figure ADR-0008 is written around and the preset's note
            // quotes, so it is where the control starts. The ceiling is the component's
            // own, because past it the splice stops being rare enough to hide.
            cents: FloatParam::new(
                "Cents",
                9.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: MAX_CENTS,
                },
            )
            .with_unit(" ¢")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // The component's own blend, not a second one over it: see the module note.
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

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

pub struct ReverbLabMicropitch {
    params: Arc<MicropitchParams>,
    micropitch: Micropitch,
    /// The input, copied so the component can read it while writing the host's buffer.
    /// `Micropitch::process` is not in-place, and allocating here rather than on the audio
    /// thread is `dsp-core`'s contract holding in this crate's buffers too.
    scratch: (Vec<f32>, Vec<f32>),
    sample_rate: f32,
}

impl Default for ReverbLabMicropitch {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(MicropitchParams::default()),
            micropitch: Micropitch::new(sample_rate),
            scratch: (Vec::new(), Vec::new()),
            sample_rate,
        }
    }
}

impl Plugin for ReverbLabMicropitch {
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

    type Editor = EguiEditor<MicropitchApp>;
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
        self.micropitch.prepare(buffer_config.sample_rate);
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.scratch.0.resize(max_block, 0.0);
        self.scratch.1.resize(max_block, 0.0);
        true
    }

    fn reset(&mut self) {
        self.micropitch.clear();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let n = buffer.samples();
        if n > self.scratch.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        self.micropitch.set_detune_cents(p.cents.value());
        self.micropitch.set_mix(p.mix.value());

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.scratch.0[..n].copy_from_slice(left);
        self.scratch.1[..n].copy_from_slice(right);
        self.micropitch
            .process(&self.scratch.0[..n], &self.scratch.1[..n], left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for ReverbLabMicropitch {
    const CLAP_ID: &'static str = "dev.bitshop.micropitch";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A few cents of detune, opposite on each side");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::PitchShifter,
    ];
}

impl Vst3Plugin for ReverbLabMicropitch {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMicroPtch";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}

pub struct MicropitchApp {
    params: Arc<MicropitchParams>,
    /// Held rather than rebuilt per frame: see [`assets::Background`].
    background: assets::Background,
    gui: Option<GuiContext>,
}

impl NiceEguiApp for MicropitchApp {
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
    p: &MicropitchParams,
    setter: &ParamSetter,
    background: &mut assets::Background,
) -> egui::Vec2 {
    chrome(ui, "bitshop-micropitch", MIN_SIZE, background, |ui| {
        title(ui, TITLE);
        section(ui, "Micropitch", None, |ui| {
            knobs(ui, |ui| {
                knob(ui, "Cents", &p.cents, setter);
                knob(ui, "Mix", &p.mix, setter);
                knob(ui, "Out Gain", &p.output_gain, setter);
            });
        });
    })
}

pub fn create(params: Arc<MicropitchParams>) -> Option<EguiEditor<MicropitchApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(320.0, 180.0)),
        ),
        MicropitchApp {
            params,
            gui: None,
            background: assets::Background::default(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The front end carries the detuner's parameters and none of the engine's.
    ///
    /// Three, and the mix is the component's own blend rather than a second one stacked
    /// over it — see the module note on why that matters here specifically.
    #[test]
    fn the_micropitch_front_end_owns_only_what_it_uses() {
        let params = MicropitchParams::default();
        let ids: Vec<String> = Params::param_map(&params)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();

        let mut expected = vec!["cents", "mix", "outgain"];
        expected.sort_unstable();
        let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, expected, "the micropitch front end's parameters");
    }

    /// The detune starts where ADR-0008 and the preset's note both put it.
    #[test]
    fn the_detune_defaults_to_the_nine_cents_the_record_is_written_around() {
        assert_eq!(MicropitchParams::default().cents.default_plain_value(), 9.0);
    }
}
