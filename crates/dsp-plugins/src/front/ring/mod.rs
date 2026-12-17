//! The Ring front end: one carrier, and the three effects it reaches.
//!
//! A chain over [`dsp_core::RingMod`] and nothing else — no network, no delay line, no
//! second stage. The shortest signal path in the suite: multiply, then the output level.
//!
//! **Tremolo, amplitude modulation and ring modulation are one control here, not three
//! plugins and not a mode switch.** Depth is the offset of the carrier against the dry
//! signal, and the two boundaries fall out of the arithmetic rather than being chosen: the
//! gain's mean is `1 - depth`, so the input tone is gone at one, and the gain's floor is
//! `1 - 2 depth`, so the carrier starts crossing zero at a half. Which of the three names a
//! setting has earned is the readout beside Depth, and the component's header carries the
//! expression. ADR-0029 is what a mode has to justify, `dsp-core/src/effects/README.md`
//! is why this is a second block over the same oscillator rather than a wider range on
//! the Tremolo, and
//! `--bin sidebands` is where the claim is measured instead of asserted.
//!
//! **There is no Mix knob, and there is no room for one.** Blending the dry against the wet
//! at `m` is the gain law again at depth `m * depth`, exactly, which
//! `a_blend_against_the_dry_is_this_control_again` holds the component to. A Mix here would
//! be a second copy of Depth with a different label, and the panel would then have two
//! controls that cannot disagree.
//!
//! **Sync reaches one of the three regions and not the others**, which is the honest shape
//! of it: the fastest division a host offers is still near the bottom of hearing, so a
//! synced carrier is a tremolo in time with the track and cannot be anything else. That is
//! worth having — the slow end of this axis *is* a tremolo, and a tremolo wants to be in
//! time — and it is why the division sits in the Rate knob's own cell rather than on a row
//! that would speak for the whole panel.
//!
//! **The shape axis is a timbre control at audio rate, and it is what folds.** A sine
//! carrier puts energy at the sum and the difference and nowhere else, so nothing it can
//! make reaches Nyquist at any setting this offers; every other point on the axis gives the
//! carrier harmonics of its own, and those reach Nyquist long before the fundamental does.
//! `--bin sidebands` has the figures and `dsp-core/src/effects/README.md` says why they
//! are left in rather than oversampled away.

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
    chrome, knob, knob_switched, knobs, scope, section, title, user_bank_row, Trace, UserBank,
    SCOPE_POINTS,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{
    host_tempo, set_host_tempo, swept_rate_hz, TempoDivision, DEFAULT_TEMPO, HALF_TURN_DEGREES,
};
use crate::VENDOR_NAME;
use dsp_core::{ring_region, DenormalGuard, LfoShape, RingMod, RingRegion, MAX_CARRIER_HZ};

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Ring";

/// How small the window may be dragged. Below this the knob rows start to wrap.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(560.0, 200.0);

/// The slowest carrier the knob reaches, in hertz.
///
/// Twenty seconds a cycle, which is the far end of the tremolo region rather than a rate
/// anybody plays. The knob has to reach it because the axis is continuous and the bottom of
/// it is where one of the three names lives.
const MIN_CARRIER_HZ: f32 = 0.05;

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Ring.measured_size()
}

#[derive(Params)]
pub struct RingParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "rmcar"]
    pub carrier: FloatParam,
    #[id = "rmsync"]
    pub sync: BoolParam,
    #[id = "rmdiv"]
    pub carrier_div: EnumParam<TempoDivision>,
    #[id = "rmdepth"]
    pub depth: FloatParam,
    #[id = "rmphase"]
    pub stereo_phase: FloatParam,

    #[id = "rmshape"]
    pub shape: FloatParam,
    #[id = "rmskew"]
    pub skew: FloatParam,
    #[id = "rmbias"]
    pub bias: FloatParam,
    #[id = "rmjit"]
    pub jitter: FloatParam,

    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// The last tempo the host reported, for the panel to name the region a synced carrier
    /// stands in.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
}

impl Default for RingParams {
    fn default() -> Self {
        Self {
            editor_state: default_state(),

            // Skewed hard, because this knob spans four and a half decades and the three
            // regions are not the same size on a linear scale: a linear control would
            // spend its first hundredth of travel on the whole tremolo region and the
            // rest above it.
            carrier: FloatParam::new(
                "Ring Carrier",
                220.0,
                FloatRange::Skewed {
                    min: MIN_CARRIER_HZ,
                    max: MAX_CARRIER_HZ,
                    factor: FloatRange::skew_factor(-2.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sync: BoolParam::new("Ring Sync", false),
            carrier_div: EnumParam::new("Ring Div", TempoDivision::Eighth),

            // Full, because the plugin is called Ring and that is the setting the name
            // describes: the carrier swinging the whole way through zero with none of the
            // input tone left. Everything milder is down the same knob.
            depth: FloatParam::new("Ring Depth", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Half a turn is the two carriers in opposition, which cancels on a mono sum.
            // The range goes all the way there because it is a real setting with a real
            // cost rather than a mistake to be fenced off, and the component's
            // `half_a_turn_of_carrier_phase_cancels_in_mono` is where the cost is written.
            stereo_phase: FloatParam::new(
                "Ring Stereo",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // The axis, with the three named shapes as places to stand on it, exactly as
            // the Tremolo's is. What it means here is different: at audio rate the
            // carrier's harmonics each bring a sideband pair, so this is the difference
            // between two partials and a cluster of them.
            shape: FloatParam::new(
                "Ring Shape",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(Arc::new(|v| {
                let name = LfoShape::nearest(v);
                if (v - name.position()).abs() < 1e-3 {
                    format!("{name:?}")
                } else {
                    format!("{v:+.2}")
                }
            })),

            skew: FloatParam::new(
                "Ring Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            bias: FloatParam::new(
                "Ring Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            jitter: FloatParam::new(
                "Ring Jitter",
                0.0,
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

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),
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

/// What the carrier is set to, derived once and read by both `process` and the panel.
///
/// One derivation, so the region the readout names is the region being played. Two would be
/// two chances to decide what Sync means, and the label would then describe a plugin that
/// does not exist — `tremolo::cycle` is the same argument on the gain side.
pub fn carrier_hz(p: &RingParams) -> f32 {
    swept_rate_hz(
        p.carrier.value(),
        p.carrier_div.value(),
        p.sync.value(),
        host_tempo(&p.tempo),
        (MIN_CARRIER_HZ, MAX_CARRIER_HZ),
    )
}

/// The gain one cycle of the carrier applies, for both channels.
///
/// Not a drawing of the oscillator: a unit signal through [`RingMod::process_in_place`],
/// which is the audio path itself. The curve is therefore the gain law, the stereo phase
/// and the shape all at once, and there is no second idea of any of them to drift from the
/// first. At zero depth the path leaves the ones alone and the trace is flat at one, which
/// is exactly what that setting does.
///
/// Returns both channels and the window in milliseconds. The right is drawn behind the
/// left, so a stereo phase reads as one shape with a shadow.
fn carrier_trace(p: &RingParams) -> (Vec<f32>, Vec<f32>, f32) {
    let hz = carrier_hz(p).max(1e-4);
    // A sample rate of one cycle per `SCOPE_POINTS`, so the box holds exactly one cycle
    // whether the carrier is a two-second tremolo or a kilohertz ring.
    let mut ring = RingMod::new(SCOPE_POINTS as f32 * hz);
    configure(&mut ring, p);
    let mut left = vec![1.0; SCOPE_POINTS + 1];
    let mut right = vec![1.0; SCOPE_POINTS + 1];
    ring.process_in_place(&mut left, &mut right);
    (left, right, 1000.0 / hz)
}

/// How much of the panel the carrier picture takes.
///
/// Wider than it is tall, because what it is read for is the shape of one cycle rather
/// than a level, and shorter than the Lab's traces because this panel is one row of
/// sections and a tall box would set the height of all three.
const SCOPE_WIDTH: f32 = 240.0;
const SCOPE_HEIGHT: f32 = 110.0;

/// The gap between the picture and the knobs under it, as the Flutter's panel spaces its own.
const SCOPE_KNOB_GAP: f32 = 10.0;

/// Which of the three names the panel's settings have earned.
pub fn region(p: &RingParams) -> RingRegion {
    ring_region(carrier_hz(p), p.depth.value())
}

/// Hand the panel's settings to the carrier.
///
/// Split out of `process` because `process` needs a host's `ProcessContext` and so cannot
/// be run from a test, which would leave the one place that converts degrees to turns and
/// the one place that decides what Sync means unreachable by anything but a DAW.
/// `tremolo::cycle::configure` is the same split for the same reason.
pub fn configure(ring: &mut RingMod, p: &RingParams) {
    ring.set_carrier_hz(carrier_hz(p));
    ring.set_depth(p.depth.value());
    ring.set_shape_axis(p.shape.value());
    ring.set_skew(p.skew.value());
    ring.set_bias(p.bias.value());
    ring.set_jitter(p.jitter.value());
    ring.set_stereo_phase(p.stereo_phase.value() / (2.0 * HALF_TURN_DEGREES));
}

pub struct BitShopRing {
    params: Arc<RingParams>,
    ring: RingMod,
}

impl Default for BitShopRing {
    fn default() -> Self {
        Self {
            params: Arc::new(RingParams::default()),
            ring: RingMod::new(48_000.0),
        }
    }
}

impl Plugin for BitShopRing {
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

    type Editor = EguiEditor<RingApp>;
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
        self.ring.prepare(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.ring.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        let p = Arc::clone(&self.params);

        // Before `carrier_hz`, which reads it back out when Sync is on, as the panel does:
        // one tempo, so the region named on the panel and the carrier being played cannot
        // come from two different figures.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );

        configure(&mut self.ring, &p);

        let n = buffer.samples();
        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.ring.process_in_place(left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopRing {
    const CLAP_ID: &'static str = "dev.bitshop.ring";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("One carrier, from slow tremolo to hard ring modulation");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Distortion,
    ];
}

impl Vst3Plugin for BitShopRing {
    // Exactly 16 bytes and stable forever: it is how a host finds this plugin inside saved
    // projects, and it must differ from every other plugin this crate exports.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopRingMod01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

pub struct RingApp {
    params: Arc<RingParams>,
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, which is editor state and not a parameter.
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source and
    /// so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
}

impl NiceEguiApp for RingApp {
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

/// The panel itself, taking only what it draws from, so it is reachable without a host.
/// See `tremolo::panel` for why `ui` cannot be that entry point.
pub fn panel(
    ui: &mut egui::Ui,
    p: &RingParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-ring", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            section(ui, "Carrier", None, |ui| {
                knobs(ui, |ui| {
                    knob_switched(ui, "Rate", &p.carrier, &p.carrier_div, &p.sync, setter);
                    knob(ui, "Depth", &p.depth, setter);
                    knob(ui, "Stereo", &p.stereo_phase, setter);
                });
                // The region, under the two knobs that decide it. A readout and not a
                // control: the three names are places on this pair of axes, and a menu of
                // them would be the mode switch the design exists to avoid.
                ui.label(egui::RichText::new(region(p).label()).weak());
            });

            // Its own section rather than four more knobs beside Depth: these decide what
            // the carrier *is*, and the three to the left decide where it sits against the
            // signal.
            section(ui, "Shape", None, |ui| {
                // The carrier as the signal meets it: the gain law, not the oscillator.
                // Depth belongs to the section on the left and the shape to this one, and
                // the picture wants both, because what this panel is about is the one
                // curve they make together. A trace through zero is the ring region
                // happening rather than being claimed, and the readout beside Depth is
                // the same fact in words.
                let (left, right, window_ms) = carrier_trace(p);
                scope(
                    ui,
                    egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                    &[
                        Trace {
                            points: &right,
                            weight: 0.45,
                        },
                        Trace {
                            points: &left,
                            weight: 1.0,
                        },
                    ],
                    (-1.0, 1.0),
                    1.0 - p.depth.value(),
                    window_ms,
                    "",
                );
                ui.add_space(SCOPE_KNOB_GAP);
                knobs(ui, |ui| {
                    knob(ui, "Shape", &p.shape, setter);

                    knob(ui, "Skew", &p.skew, setter);
                    knob(ui, "Bias", &p.bias, setter);
                    knob(ui, "Jitter", &p.jitter, setter);
                });
            });

            section(ui, "Output", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Gain", &p.output_gain, setter);
                });
            });
        });
    })
}

/// The picker, showing the loaded preset for as long as the patch is still that preset.
fn preset_row(
    ui: &mut egui::Ui,
    p: &RingParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("ring-presets")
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

pub fn create(params: Arc<RingParams>) -> Option<EguiEditor<RingApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        RingApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("ring"),
        },
    )
}
