//! The Micropitch front end: the detuner and nothing else (ADR-0053).
//!
//! What it is and why it is shaped this way: `README.md`.
//!
//! The second front end that is a chain over `dsp-core` rather than a view of
//! [`crate::BitShopLab`], and the one that could not have been a view at all. `--bin
//! micropitch` measured why: inside `Engine` the detuner sits on the summed wet bus —
//! `trem + delay + late` — and the dry is the one path the inserts never touch, so with
//! nothing feeding that bus it reads -232.9 dB however wide its own mix is set. A view of
//! the engine showing only the detuner would have had no signal path. A chain over
//! [`dsp_core::Micropitch`] has one by construction, because the component takes its
//! input directly.
//!
//! **The offsets being here is a reversal.** This file used to argue that the 12 and 18 ms
//! the Micropitch *preset* also set were a delay's flavour rather than part of the effect,
//! and belonged to the delay front end: a level 1 ms carrier reached -7.7 dB of width
//! against the shipped preset's -7.8, so the offset was not what made it wide. That
//! measurement still stands and the conclusion drawn from it was too narrow. A few
//! milliseconds of offset is indeed a delay's flavour, but a few hundred is a second take,
//! and the detune is the only thing that stops two takes phasing.

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::Arc;

pub(crate) mod help;
mod presets;
mod voices;

pub use presets::{Preset, PRESETS};
pub use voices::{configure, detune_trace, voice_setting, DetuneTrace, VoiceSetting, VOICES};

use crate::editor::{
    chrome, grid_row, group, knob, knobs, scope, section, title, user_bank_row, Trace, UserBank,
    KNOB_WIDTH,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::VENDOR_NAME;
use dsp_core::effects::micropitch::{MAX_CENTS, MAX_DELAY_MS, MAX_DETUNE_MOD_CENTS};
use dsp_core::{DenormalGuard, Micropitch};

/// The drift picture, sized as the Modulation panel sizes its own.
const SCOPE_WIDTH: f32 = 404.0;
const SCOPE_HEIGHT: f32 = 206.0;
const SCOPE_KNOB_GAP: f32 = 10.0;
const SECTION_GAP: f32 = 6.0;

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Micropitch";

/// How small the window may be dragged. Below this the knobs start to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(560.0, 320.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Micropitch.measured_size()
}

#[derive(Params)]
pub struct MicropitchParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "cents1"]
    pub cents_1: FloatParam,
    #[id = "cents2"]
    pub cents_2: FloatParam,
    #[id = "dly1"]
    pub delay_1: FloatParam,
    #[id = "dly2"]
    pub delay_2: FloatParam,
    #[id = "lev1"]
    pub level_1: FloatParam,
    #[id = "lev2"]
    pub level_2: FloatParam,
    #[id = "pan1"]
    pub pan_1: FloatParam,
    #[id = "pan2"]
    pub pan_2: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    #[id = "mdep"]
    pub mod_depth: FloatParam,
    #[id = "mrate"]
    pub mod_rate: FloatParam,
    #[id = "mshape"]
    pub mod_shape: FloatParam,
    #[id = "mskew"]
    pub mod_skew: FloatParam,
    #[id = "mjit"]
    pub mod_jitter: FloatParam,
}

impl Default for MicropitchParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Nine cents is the figure `dsp-core/src/effects/README.md` is written
            // around, and the sides open
            // opposite because that is what makes this a widener rather than a tuning
            // error. Signed, and per side, because the two are not always a mirror: a
            // doubler leans both sides whichever way suits the part.
            cents_1: voice_cents("V1 Cents", -9.0),
            cents_2: voice_cents("V2 Cents", 9.0),

            // No offset to begin with, so the plugin opens on the detune alone and the
            // offsets are something the player reaches for.
            mod_depth: FloatParam::new(
                "Detune Depth",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: MAX_DETUNE_MOD_CENTS,
                },
            )
            .with_unit(" \u{a2}")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            // Slow by default and slow at the top. A detune that wobbles fast is vibrato,
            // which is a different effect with a different name; what this is for is
            // keeping a fixed comb from sitting still.
            mod_rate: FloatParam::new(
                "Detune Rate",
                0.3,
                FloatRange::Skewed {
                    min: 0.01,
                    max: 5.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            mod_shape: FloatParam::new(
                "Detune Shape",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            mod_jitter: FloatParam::new(
                "Detune Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),
            mod_skew: FloatParam::new(
                "Detune Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            delay_1: voice_delay("V1 Delay"),
            delay_2: voice_delay("V2 Delay"),

            // Both voices up, so the plugin opens on the widener. Turning one down is
            // how it becomes a single detuned voice against the dry.
            level_1: voice_level("V1 Level"),
            level_2: voice_level("V2 Level"),

            // Hard apart, which is the widener this plugin has always been. Bringing
            // the two together is what makes it work in mono.
            pan_1: voice_pan("V1 Pan", -1.0),
            pan_2: voice_pan("V2 Pan", 1.0),

            // The component's own blend, not a second one over it: see the module note.
            mix: FloatParam::new(
                "Micropitch Mix",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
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

/// One side's detune. Both sides are the same control twice, so the range, the unit and
/// the sign convention are stated once.
///
/// The ceiling is the component's own: past it the splice stops being rare enough for the
/// other tap to hide, which is the line between this and a pitch shifter.
fn voice_cents(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -MAX_CENTS,
            max: MAX_CENTS,
        },
    )
    .with_unit(" \u{a2}")
    .with_value_to_string(formatters::v2s_f32_rounded(1))
}

/// Where a voice sits in the field.
///
/// A voice is a mono read placed in the stereo picture rather than a channel of it, so
/// both can sit in the middle: two voices hard apart carry different pitches on different
/// sides and lose most of it when the sides are summed, and two in the centre are a
/// detune that folds down intact.
fn voice_pan(name: &'static str, default: f32) -> FloatParam {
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

/// One voice's share of the wet signal.
///
/// Separate from Mix, which is the blend both voices share: this is how much of this
/// voice reaches that blend, so one at zero is a single detune against the dry.
fn voice_level(name: &'static str) -> FloatParam {
    FloatParam::new(name, 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// One side's offset, in front of its detune.
fn voice_delay(name: &'static str) -> FloatParam {
    FloatParam::new(
        name,
        0.0,
        FloatRange::Skewed {
            min: 0.0,
            max: MAX_DELAY_MS,
            // Most of the useful settings are the first few milliseconds and the rest of
            // the travel is for the doubling, so the low end gets the room.
            factor: FloatRange::skew_factor(-2.0),
        },
    )
    .with_unit(" ms")
    .with_value_to_string(formatters::v2s_f32_rounded(1))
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

pub struct BitShopMicropitch {
    params: Arc<MicropitchParams>,
    micropitch: Micropitch,
    /// The input, copied so the component can read it while writing the host's buffer.
    /// `Micropitch::process` is not in-place, and allocating here rather than on the audio
    /// thread is `dsp-core`'s contract holding in this crate's buffers too.
    scratch: (Vec<f32>, Vec<f32>),
    sample_rate: f32,
}

impl Default for BitShopMicropitch {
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

impl Plugin for BitShopMicropitch {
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

        // Through the same call the picture is drawn from, so the two cannot drift.
        configure(&mut self.micropitch, &voice_setting(&p));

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

impl ClapPlugin for BitShopMicropitch {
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

impl Vst3Plugin for BitShopMicropitch {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMicroPtch";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}

pub struct MicropitchApp {
    params: Arc<MicropitchParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter:
    /// the host saves where the controls stand, and the name is only how they got there.
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source
    /// and so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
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
        let setter = gui.param_setter();
        panel(ui, &self.params, &setter, &mut self.preset, &mut self.bank);
    }
}

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &MicropitchParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-micropitch", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer the same question,
            // and a player looking for "where are my presets" looks where presets are.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            // A group per control with the voices inside it, which is the delay panel's
            // idiom: the caption says what the pair is and the knobs under it say which
            // voice. They are V1 and V2 rather than L and R because a voice is placed by
            // its own Pan and is not a channel; hard apart is only where they start.
            section(ui, "Voices", None, |ui| {
                knobs(ui, |ui| {
                    group(ui, "Detune", VOICES, |ui| {
                        knob(ui, "V1", &p.cents_1, setter);
                        knob(ui, "V2", &p.cents_2, setter);
                    });
                    group(ui, "Delay", VOICES, |ui| {
                        knob(ui, "V1", &p.delay_1, setter);
                        knob(ui, "V2", &p.delay_2, setter);
                    });
                    // One voice at zero is a single detune against the dry, which is why
                    // this is a level per voice rather than a balance between them.
                    group(ui, "Level", VOICES, |ui| {
                        knob(ui, "V1", &p.level_1, setter);
                        knob(ui, "V2", &p.level_2, setter);
                    });
                    // Both in the centre is the mono setting: a detune that is still a
                    // detune after the sides are summed.
                    group(ui, "Pan", VOICES, |ui| {
                        knob(ui, "V1", &p.pan_1, setter);
                        knob(ui, "V2", &p.pan_2, setter);
                    });
                });
            });

            section(ui, "Output", None, |ui| {
                knobs(ui, |ui| {
                    // The component's own blend, not a second one over it.
                    knob(ui, "Mix", &p.mix, setter);
                    knob(ui, "Out Gain", &p.output_gain, setter);
                });
            });
        });

        ui.add_space(SECTION_GAP);

        // The picture is of the detunes themselves, signed, so a pair leaning opposite
        // ways is two curves either side of zero and the depth opens them out. Drawn
        // under the voices rather than beside them because it is about both of them.
        section(ui, "Detune Drift", None, |ui| {
            ui.vertical(|ui| {
                let trace = detune_trace(&voice_setting(p));
                let traces: Vec<Trace<'_>> = trace
                    .voices
                    .iter()
                    .map(|points| Trace {
                        points,
                        // Both voices are the subject here — there are two of them and
                        // the point is what they do to each other.
                        weight: 1.0,
                    })
                    .collect();
                scope(
                    ui,
                    egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                    &traces,
                    (trace.low_cents, trace.high_cents),
                    // Zero, which is where a voice that is not detuned sits.
                    0.0,
                    trace.cycle_ms,
                    " \u{a2}",
                );
                ui.add_space(SCOPE_KNOB_GAP);
                let lead = (SCOPE_WIDTH - 5.0 * KNOB_WIDTH) * 0.5;
                grid_row(ui, lead.max(0.0), |ui| {
                    knob(ui, "Depth", &p.mod_depth, setter);
                    knob(ui, "Rate", &p.mod_rate, setter);
                    knob(ui, "Shape", &p.mod_shape, setter);
                    knob(ui, "Skew", &p.mod_skew, setter);
                    knob(ui, "Jitter", &p.mod_jitter, setter);
                });
            });
        });
    })
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &MicropitchParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("micropitch-presets")
        .selected_text(showing.map_or("", |i| PRESETS[i].name))
        .width(180.0)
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

pub fn create(params: Arc<MicropitchParams>) -> Option<EguiEditor<MicropitchApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        MicropitchApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("micropitch"),
        },
    )
}

#[cfg(test)]
mod tests;
