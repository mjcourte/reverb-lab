//! The Flutter front end: a compressor with an oscillator inside its detector (ADR-0053).
//!
//! A chain over [`dsp_core::Compressor`], and it could not have been a view of
//! [`crate::BitShopLab`]: the Lab's dynamics are a ducker keyed on the input, which moves
//! one gain by a fixed amount, and nothing in it has a threshold, a ratio or a knee for a
//! sweep to reach.
//!
//! **What the sweep is for.** A tremolo placed after a compressor runs whatever the music
//! does, because it is a gain with a clock. A sweep placed *inside* the compressor only
//! moves what the compressor is already moving, so it is a tremolo the signal has to earn
//! by crossing the threshold: quiet passages stay still, loud ones flutter, and the depth
//! follows the playing rather than the bar line. That property is the whole reason this is
//! a plugin rather than two plugins in a row, and
//! `a_signal_below_the_threshold_does_not_flutter_however_wide_the_sweep` is where it is
//! pinned.
//!
//! **Two depths, one oscillator.** The sweep reaches two places and they do very
//! different amounts of work. Release Flutter walks the release time; Sweep walks the
//! threshold. One oscillator drives both, with a depth each, which is the arrangement the
//! reverb's network already uses for its three modulators — one gesture, several
//! destinations, and no mode deciding which is live.
//!
//! **Release Flutter measures as almost nothing, and is here anyway.** `--bin flutter` has
//! the table: sweeping the release across two octaves earns between -0.40 and +0.05 dB of
//! extra envelope movement on every program measured, which is to say none. The reason is
//! structural rather than a tuning problem — release governs how fast gain reduction
//! recovers and not where it is recovering *to*, so on material that recovers fully
//! between events it changes the journey and not the destination. It is kept because it
//! does shift the mean reduction by around half a decibel and because removing it would
//! leave the measurement with nothing to point at; it is labelled honestly and it is not
//! the control to reach for. Sweep is.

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

use crate::editor::{
    chrome, group, knob, knobs, lfo_cycle, meter, scope, section, title, user_bank_row,
    MeterOrigin, Trace, UserBank, KNOB_WIDTH, ROW_SPACING,
};
use crate::meters::{Meters, METER_CEILING_DB, METER_FLOOR_DB};
use crate::params::GAIN_SMOOTH_MS;
use crate::VENDOR_NAME;
use dsp_core::{Compressor, DenormalGuard};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Flutter";

/// How small the window may be dragged. Below this the knobs start to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(520.0, 300.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Flutter.measured_size()
}

#[derive(Params)]
pub struct FlutterParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "cmpthr"]
    pub threshold: FloatParam,
    #[id = "cmprat"]
    pub ratio: FloatParam,
    #[id = "cmpknee"]
    pub knee: FloatParam,
    #[id = "cmpatk"]
    pub attack: FloatParam,
    #[id = "cmprel"]
    pub release: FloatParam,
    #[id = "cmpmk"]
    pub makeup: FloatParam,

    #[id = "cmpfswp"]
    pub flutter_sweep: FloatParam,
    #[id = "cmpfdep"]
    pub flutter_release: FloatParam,
    #[id = "cmpfrate"]
    pub flutter_rate: FloatParam,
    #[id = "cmpfshp"]
    pub flutter_shape: FloatParam,
    #[id = "cmpfskw"]
    pub flutter_skew: FloatParam,
    #[id = "cmpfbia"]
    pub flutter_bias: FloatParam,
    #[id = "cmpfjit"]
    pub flutter_jitter: FloatParam,

    #[id = "cmpmix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// What the audio thread is seeing, for the two bars on the panel. Not a parameter:
    /// nothing sets it, no host automates it, and a patch does not carry it. It travels
    /// here because the editor is built from the parameters and this is what the editor
    /// has to read.
    pub meters: Arc<Meters>,
}

impl Default for FlutterParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            threshold: FloatParam::new(
                "Threshold",
                -18.0,
                FloatRange::Linear {
                    min: -60.0,
                    max: 0.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // Skewed, because the useful detail is all between 1 and 6 and the top of the
            // range is one setting ("limiting") rather than a region.
            ratio: FloatParam::new(
                "Ratio",
                4.0,
                FloatRange::Skewed {
                    min: 1.0,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            knee: FloatParam::new(
                "Knee",
                6.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            attack: FloatParam::new(
                "Attack",
                10.0,
                FloatRange::Skewed {
                    min: 0.1,
                    max: 200.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // The control the flutter walks, so its range is wide enough for the sweep to
            // have somewhere to go at both ends.
            release: FloatParam::new(
                "Release",
                150.0,
                FloatRange::Skewed {
                    min: 10.0,
                    max: 2000.0,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            makeup: FloatParam::new(
                "Makeup",
                0.0,
                FloatRange::Linear {
                    min: -12.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            // The one that does the work. In decibels because that is what a threshold is
            // measured in, and 24 dB because beyond that the quiet half of every cycle
            // stops compressing at all and the effect becomes a gate with a clock.
            flutter_sweep: FloatParam::new(
                "Flutter Sweep",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 24.0,
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            flutter_release: FloatParam::new(
                "Release Flutter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            flutter_rate: FloatParam::new(
                "Flutter Rate",
                4.0,
                FloatRange::Skewed {
                    min: 0.05,
                    max: 20.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_shape: FloatParam::new(
                "Flutter Shape",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_skew: FloatParam::new(
                "Flutter Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_bias: FloatParam::new(
                "Flutter Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            flutter_jitter: FloatParam::new(
                "Flutter Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            // Parallel compression, and the reason the flutter is worth blending rather
            // than only dialling down: half of a hard flutter under the dry signal is a
            // different sound from a gentle flutter on its own.
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            meters: Arc::new(Meters::new()),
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

pub struct BitShopFlutter {
    params: Arc<FlutterParams>,
    comp: Compressor,
    /// The rate the host last activated at, which the meters need to turn a block into an
    /// amount of time. The compressor keeps its own; this is the same number and not a
    /// second opinion, because both are set from `activate` and nothing else writes it.
    sample_rate: f32,
}

impl Default for BitShopFlutter {
    fn default() -> Self {
        Self {
            params: Arc::new(FlutterParams::default()),
            // Both from the same guess, and both replaced the moment a host activates
            // this: a plugin that has never been activated has processed nothing, so the
            // only thing either number has to be is finite.
            sample_rate: 48_000.0,
            comp: Compressor::new(48_000.0),
        }
    }
}

impl Plugin for BitShopFlutter {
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

    type Editor = EguiEditor<FlutterApp>;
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
        self.comp.prepare(buffer_config.sample_rate);
        self.sample_rate = buffer_config.sample_rate;
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.comp.reset();
        self.params.meters.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);
        self.comp.set_threshold_db(p.threshold.value());
        self.comp.set_ratio(p.ratio.value());
        self.comp.set_knee_db(p.knee.value());
        self.comp.set_times_ms(p.attack.value(), p.release.value());
        self.comp.set_makeup_db(p.makeup.value());
        self.comp.set_mix(p.mix.value());
        self.comp
            .set_flutter(p.flutter_release.value(), p.flutter_rate.value());
        self.comp.set_threshold_sweep_db(p.flutter_sweep.value());
        self.comp.set_flutter_shape(
            p.flutter_shape.value(),
            p.flutter_skew.value(),
            p.flutter_bias.value(),
            p.flutter_jitter.value(),
        );

        // The peak of what leaves, and the reduction in force when the block ends. Both
        // are taken here rather than inside the compressor, because the level the panel
        // should show is the one the host receives: output gain included, and after the
        // mix has put the dry signal back.
        let mut peak = 0.0f32;
        let mut frames = 0usize;
        for mut frame in buffer.iter_samples() {
            let (l, r) = {
                let mut it = frame.iter_mut();
                let l = it.next().unwrap();
                let r = it.next().unwrap();
                (*l, *r)
            };
            let (wl, wr) = self.comp.process_sample(l, r);
            let gain = p.output_gain.smoothed.next();
            let (out_l, out_r) = (wl * gain, wr * gain);
            peak = peak.max(out_l.abs()).max(out_r.abs());
            frames += 1;
            let mut it = frame.iter_mut();
            *it.next().unwrap() = out_l;
            *it.next().unwrap() = out_r;
        }
        p.meters.feed(
            peak,
            self.comp.gain_reduction_db(),
            frames,
            self.sample_rate,
        );

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopFlutter {
    const CLAP_ID: &'static str = "dev.bitshop.flutter";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A compressor with an oscillator inside its detector");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Compressor,
    ];
}

impl Vst3Plugin for BitShopFlutter {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopFlutterCm";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

pub struct FlutterApp {
    params: Arc<FlutterParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source and
    /// so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for FlutterApp {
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
    p: &FlutterParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-flutter", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            // The ordinary compressor, which has to be a good one first: the flutter is
            // worth nothing on top of a compressor nobody would otherwise use.
            section(ui, "Compressor", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Threshold", &p.threshold, setter);
                    knob(ui, "Ratio", &p.ratio, setter);
                    knob(ui, "Knee", &p.knee, setter);
                    knob(ui, "Makeup", &p.makeup, setter);
                });
                knobs(ui, |ui| {
                    group(ui, "Ballistics", 2, |ui| {
                        knob(ui, "Attack", &p.attack, setter);
                        knob(ui, "Release", &p.release, setter);
                    });
                });
            });

            section(ui, "Output", None, |ui| {
                // The two bars in the row with the two knobs that move them: Out Gain
                // raises the level bar directly, and Mix decides how much of the
                // compressed signal — and so how much of the reduction — reaches it. A
                // meter section of its own would have put the readings a panel away from
                // the controls they answer to.
                knobs(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
                    knob(ui, "Out Gain", &p.output_gain, setter);
                    meter(
                        ui,
                        "Out",
                        p.meters.level_db(),
                        (METER_FLOOR_DB, METER_CEILING_DB),
                        MeterOrigin::Bottom,
                    );
                    meter(
                        ui,
                        "Reduction",
                        p.meters.reduction_db(),
                        (GR_FLOOR_DB, 0.0),
                        MeterOrigin::Top,
                    );
                });
            });
        });

        // Sweep first and alone in its group, because it is the one that does the work:
        // Release Flutter measures as almost nothing (`--bin flutter`) and sits beside it
        // so that the pair reads as two depths on one oscillator rather than as a choice.
        section(ui, "Flutter", None, |ui| {
            // The threshold against time, in decibels, which is the thing the sweep
            // actually moves: the shape controls are abstract until something shows what
            // they do to it. The box spans the sweep's whole range rather than the sweep
            // in play, so depth reads as the height of the trace -- a box that fitted
            // itself to its contents would make every depth look the same.
            //
            // With the sweep shut the trace is flat, and that is the honest picture
            // rather than a broken one: nothing is moving. It is also why Release
            // Flutter has no trace here. It moves a rate rather than a level, and
            // drawing it would be claiming an effect `--bin flutter` says it does not
            // have.
            let (points, window_ms) = sweep_trace(p);
            let reach = p.flutter_sweep.preview_plain(1.0);
            let rest = p.threshold.value();
            let row_width = 4.0 * KNOB_WIDTH + 3.0 * ROW_SPACING;
            ui.allocate_ui_with_layout(
                egui::vec2(row_width, SCOPE_HEIGHT),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    scope(
                        ui,
                        egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                        &[Trace {
                            points: &points,
                            weight: 1.0,
                        }],
                        (rest - reach, rest + reach),
                        rest,
                        window_ms,
                        " dB",
                    );
                },
            );
            ui.add_space(SCOPE_KNOB_GAP);
            knobs(ui, |ui| {
                group(ui, "Destination", 2, |ui| {
                    knob(ui, "Sweep", &p.flutter_sweep, setter);
                    knob(ui, "Release", &p.flutter_release, setter);
                });
                group(ui, "Oscillator", 1, |ui| {
                    knob(ui, "Rate", &p.flutter_rate, setter);
                });
            });
            // The bare cycle beside the four knobs that shape it, because the trace
            // above is the threshold and the threshold stops moving when Sweep is shut.
            // These four still do something there — the oscillator drives Release
            // Flutter as well — and this is the only picture that shows it. Minus one
            // to one, which is the oscillator's own range: what the two destinations
            // make of it is their scale, not this one.
            ui.horizontal(|ui| {
                knobs(ui, |ui| {
                    group(ui, "Waveform", 4, |ui| {
                        knob(ui, "Shape", &p.flutter_shape, setter);
                        knob(ui, "Skew", &p.flutter_skew, setter);
                        knob(ui, "Bias", &p.flutter_bias, setter);
                        knob(ui, "Jitter", &p.flutter_jitter, setter);
                    });
                });
                ui.add_space(SCOPE_KNOB_GAP);
                let (wave, window_ms) = wave(p);
                scope(
                    ui,
                    egui::vec2(WAVE_WIDTH, WAVE_HEIGHT),
                    &[Trace {
                        points: &wave,
                        weight: 1.0,
                    }],
                    (-1.0, 1.0),
                    0.0,
                    window_ms,
                    "",
                );
            });
        });
    })
}

/// How deep the reduction bar goes.
///
/// Twenty-four decibels is past where this compressor is being used as a compressor and
/// into where it is being used as an effect, so a bar on the floor is a statement rather
/// than a scale that ran out. The level bar keeps the meter module\x27s own floor, which is a
/// level and not a reduction.
const GR_FLOOR_DB: f32 = -24.0;

const SCOPE_WIDTH: f32 = 300.0;

/// The waveform picture beside the shape knobs, which is smaller than the trace above it
/// because it is a reference and not the subject: the threshold is what the panel is for.
const WAVE_WIDTH: f32 = 180.0;
const WAVE_HEIGHT: f32 = 96.0;
const SCOPE_HEIGHT: f32 = 128.0;
/// Between the picture and the controls under it, so the two read as one block rather
/// than as a box that happens to sit above some knobs.
const SCOPE_KNOB_GAP: f32 = 10.0;

/// The bare oscillator over one cycle, and the window it spans in milliseconds.
///
/// The panel's own shape settings through [`lfo_cycle`], so the curve comes from the code
/// the audio runs through rather than from a second idea of what the waveform is. Jitter
/// makes each cycle differ from the last, which is the point of it, so the picture is one
/// cycle of many rather than the cycle.
fn wave(p: &FlutterParams) -> (Vec<f32>, f32) {
    lfo_cycle(
        p.flutter_rate.value(),
        p.flutter_shape.value(),
        p.flutter_skew.value(),
        p.flutter_bias.value(),
        p.flutter_jitter.value(),
    )
}

/// The swept threshold over one cycle, in decibels: the wave through the law the
/// compressor evaluates, about the threshold it rests at.
fn sweep_trace(p: &FlutterParams) -> (Vec<f32>, f32) {
    let (wave, window_ms) = wave(p);
    let rest = p.threshold.value();
    let sweep = p.flutter_sweep.value();
    // The same expression `Compressor::threshold_now_db` evaluates.
    (
        wave.into_iter().map(|v| rest + sweep * v).collect(),
        window_ms,
    )
}

fn preset_row(
    ui: &mut egui::Ui,
    p: &FlutterParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("flutter-presets")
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

pub fn create(params: Arc<FlutterParams>) -> Option<EguiEditor<FlutterApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        FlutterApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("flutter"),
        },
    )
}

#[cfg(test)]
mod tests;
