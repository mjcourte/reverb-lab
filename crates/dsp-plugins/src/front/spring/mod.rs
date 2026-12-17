//! The Spring front end: a tank and the amplifier around it (ADR-0053).
//!
//! What it is and why it is shaped this way: `README.md`.
//!
//! A chain over [`dsp_core::SpringTank`] rather than a view of [`crate::BitShopLab`], and
//! like the micropitch it could not have been a view. The Lab's engine is a feedback delay
//! network, every line of which has constant group delay; a spring's whole character is
//! that its group delay is *not* constant, and `--bin groupdelay` has long measured the
//! network as a flat mean with a large spread. There is no setting of that engine which
//! disperses, so there was nothing for a view to show. Issue #11 has the argument and
//! `--bin spring` has the figures.
//!
//! **Four controls, because a tank has about that many things you can do to it.** A real
//! spring reverb is a box with a send level and that is most of it. Size is the one
//! physical property worth reaching — a longer tank is a different tank — and Drive and
//! Emphasis are the amplifier it sits in rather than the tank itself. Decay is deliberately
//! not here: a spring rings for as long as a spring rings, and a knob for it would be a
//! control over a thing the structure already decides.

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

pub use presets::{Preset, PRESETS};

use crate::editor::{chrome, knob, knobs, section, title, user_bank_row, UserBank};
use crate::params::GAIN_SMOOTH_MS;
use crate::VENDOR_NAME;
use dsp_core::{DenormalGuard, SpringTank, SPRING_SIZE_RANGE};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Spring";

/// How small the window may be dragged. Below this the knobs start to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(420.0, 200.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Spring.measured_size()
}

#[derive(Params)]
pub struct SpringParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "sprsize"]
    pub size: FloatParam,
    #[id = "sprdrv"]
    pub drive: FloatParam,
    #[id = "spremph"]
    pub emphasis: FloatParam,
    #[id = "sprmix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,
}

impl Default for SpringParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // One at the middle, which is the tank the lengths were written for. The ends
            // are the component's, because past them the springs stop being springs:
            // too short and the modes spread out of the band, too long and the line runs
            // out.
            size: FloatParam::new(
                "Tank Size",
                1.0,
                FloatRange::Linear {
                    min: SPRING_SIZE_RANGE.0,
                    max: SPRING_SIZE_RANGE.1,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Zero is a wire on both stages, as every point on the character axis is at
            // zero, so a session that never touches this is the clean tank. See
            // `dsp-core/src/controls/character/README.md`.
            drive: FloatParam::new(
                "Tank Drive",
                0.25,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            emphasis: FloatParam::new("Emphasis", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // A third, because a spring in an amplifier is an effect you add to a sound
            // rather than one you replace it with.
            mix: FloatParam::new("Spring Mix", 0.3, FloatRange::Linear { min: 0.0, max: 1.0 })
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

pub struct BitShopSpring {
    params: Arc<SpringParams>,
    tank: SpringTank,
}

impl Default for BitShopSpring {
    fn default() -> Self {
        Self {
            params: Arc::new(SpringParams::default()),
            tank: SpringTank::new(48_000.0),
        }
    }
}

impl Plugin for BitShopSpring {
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

    type Editor = EguiEditor<SpringApp>;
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
        self.tank.prepare(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.tank.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        self.tank.set_size(p.size.value());
        self.tank.set_drive(p.drive.value());
        self.tank.set_emphasis(p.emphasis.value());
        self.tank.set_mix(p.mix.value());

        for mut frame in buffer.iter_samples() {
            let (l, r) = {
                let mut it = frame.iter_mut();
                let l = it.next().unwrap();
                let r = it.next().unwrap();
                (*l, *r)
            };
            let (wl, wr) = self.tank.process(l, r);
            let gain = p.output_gain.smoothed.next();
            let mut it = frame.iter_mut();
            *it.next().unwrap() = wl * gain;
            *it.next().unwrap() = wr * gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopSpring {
    const CLAP_ID: &'static str = "dev.bitshop.spring";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A spring tank, and the amplifier it sits in");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Reverb,
    ];
}

impl Vst3Plugin for BitShopSpring {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopSpringTnk";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}

pub struct SpringApp {
    params: Arc<SpringParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source
    /// and so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for SpringApp {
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
    p: &SpringParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-spring", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer the same question,
            // and a player looking for "where are my presets" looks where presets are.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            // The tank, which is one physical property and nothing else.
            section(ui, "Tank", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Size", &p.size, setter);
                });
            });

            // The amplifier it sits in. Both of these are the circuit around the tank
            // rather than the tank, which is why they are not in the box above.
            section(ui, "Amplifier", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Drive", &p.drive, setter);
                    knob(ui, "Emphasis", &p.emphasis, setter);
                });
            });

            section(ui, "Output", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
                    knob(ui, "Out Gain", &p.output_gain, setter);
                });
            });
        });
    })
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &SpringParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("spring-presets")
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

pub fn create(params: Arc<SpringParams>) -> Option<EguiEditor<SpringApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        SpringApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("spring"),
        },
    )
}

#[cfg(test)]
mod tests;
