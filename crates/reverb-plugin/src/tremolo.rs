//! The Tremolo front end: the component, the dry, and nothing else (ADR-0053).
//!
//! The first front end that is **not** a view of [`crate::ReverbLab`]. ADR-0053 settles
//! that a front end is a chain over `reverb-core` rather than a view of `Engine`, and this
//! is what that means in practice: a [`reverb_core::Tremolo`], a dry path to blend it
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

use crate::editor::{choice, knob, knobs, section};
use crate::ModShape;
use reverb_core::{DenormalGuard, Tremolo};

/// The window, which needs to hold one panel and not twelve.
const WIDTH: u32 = 420;
const HEIGHT: u32 = 260;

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
                "Rate",
                4.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            depth: FloatParam::new("Depth", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            shape: EnumParam::new("Shape", ModShape::Sine),

            // Half a turn is the two channels in opposition, which is an auto-pan rather
            // than a tremolo: the same control reaching a different effect, so the range
            // goes all the way there deliberately.
            stereo_phase: FloatParam::new("Stereo", 0.0, FloatRange::Linear { min: 0.0, max: 0.5 })
                .with_unit(" turns")
                .with_value_to_string(formatters::v2s_f32_rounded(3)),

            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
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
    EguiEditorState::from_size(LogicalSize::new(WIDTH as f64, HEIGHT as f64), 1.0)
}

pub struct ReverbLabTremolo {
    params: Arc<TremoloParams>,
    tremolo: Tremolo,
    /// The dry, kept so the wet can be blended against it. Allocated in `activate` and
    /// never on the audio thread, which is `reverb-core`'s contract and holds here too
    /// even though the buffers are this crate's.
    dry: (Vec<f32>, Vec<f32>),
    sample_rate: f32,
}

impl Default for ReverbLabTremolo {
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

impl Plugin for ReverbLabTremolo {
    const NAME: &'static str = "Reverb Lab Tremolo";
    const VENDOR: &'static str = "Reverb Lab";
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

impl ClapPlugin for ReverbLabTremolo {
    const CLAP_ID: &'static str = "dev.reverb-lab.tremolo";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Stereo tremolo and auto-pan");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Tremolo,
    ];
}

impl Vst3Plugin for ReverbLabTremolo {
    // Exactly 16 bytes and stable forever: it is how a host finds this plugin inside saved
    // projects, and it must differ from every other plugin this crate exports.
    const VST3_CLASS_ID: [u8; 16] = *b"RvbLabTremolo001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct TremoloApp {
    params: Arc<TremoloParams>,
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
        let setter = gui.param_setter();
        let setter = &setter;
        let p = &self.params;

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
    }
}

pub fn create(params: Arc<TremoloParams>) -> Option<EguiEditor<TremoloApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(360.0, 220.0)),
        ),
        TremoloApp { params, gui: None },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ReverbLab;

    /// No two plugins this crate exports may share an identity.
    ///
    /// The one part of a split a host will not forgive: a project saves the class ID, so a
    /// collision loads the wrong plugin into a session that was mixed with the other, and
    /// `nice_export_clap!` only refuses duplicate CLAP IDs — the VST3 class ID is this
    /// test's job alone. Every front end added to the suite belongs in the lists below.
    ///
    /// It asserts on `VST3_CLASS_ID` rather than the `PLATFORM_VST3_CLASS_ID` a host
    /// actually sees, which is sound because the platform form is the same bytes permuted
    /// within the GUID's fields: a permutation is injective, so two IDs that differ here
    /// differ there. Searching a built bundle for these as text finds nothing for the same
    /// reason, and that is not a sign the plugin is missing — the factory carries both
    /// names.
    #[test]
    fn every_exported_plugin_has_an_identity_of_its_own() {
        let clap_ids = [
            <ReverbLab as ClapPlugin>::CLAP_ID,
            <ReverbLabTremolo as ClapPlugin>::CLAP_ID,
        ];
        let class_ids = [
            <ReverbLab as Vst3Plugin>::VST3_CLASS_ID,
            <ReverbLabTremolo as Vst3Plugin>::VST3_CLASS_ID,
        ];
        let names = [
            <ReverbLab as Plugin>::NAME,
            <ReverbLabTremolo as Plugin>::NAME,
        ];

        for i in 0..clap_ids.len() {
            for j in (i + 1)..clap_ids.len() {
                assert_ne!(clap_ids[i], clap_ids[j], "two front ends share a CLAP id");
                assert_ne!(
                    class_ids[i], class_ids[j],
                    "two front ends share a VST3 class id, which loads one in place of the \
                     other inside a saved project"
                );
                assert_ne!(names[i], names[j], "two front ends share a name");
            }
        }
    }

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
