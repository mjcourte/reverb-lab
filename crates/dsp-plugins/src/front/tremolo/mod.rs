//! The Tremolo front end: an oscillator on the gain, and the amplifier it drives.
//!
//! The first front end that was *not* a view of [`crate::BitShopLab`], and still the
//! smallest chain in the suite: a [`dsp_core::Tremolo`], a [`dsp_core::Character`] block
//! behind it, a dry path to blend against, and an output gain. No FDN, no stereo delay, no
//! feed matrix, and no parameters for any of them — a view of `Engine` showing only the
//! tremolo would still carry all of it, because the tremolo is an insert in that chain
//! rather than the whole of one (ADR-0053).
//!
//! Three things here are worth stating before anything is changed.
//!
//! **The oscillator is the whole oscillator.** Shape is an axis with the three named
//! waveforms as places to stand on it, and Skew, Bias and Jitter reach the same [`dsp_core::Lfo`]
//! the delay sweeps use. A tremolo offering three waveforms where the Modulation panel
//! offers an axis would be the same control with less of it (ADR-0029).
//!
//! **A harmonic tremolo is a second offset on the same oscillator.** Stereo is the offset
//! between the two sides and Bands is the offset between the two halves of the spectrum;
//! at zero each is the plain tremolo it was, and at half a turn one is an auto-pan and the
//! other is the Brownface circuit. Neither is a mode and there is no second signal path:
//! the split is complementary, so the halves sum back to the signal exactly and the zero
//! end is bit-exact rather than nearly right. [`dsp_core::Tremolo`]'s header carries the
//! argument and `a_band_offset_of_zero_is_exactly_the_tremolo_it_was` is the measurement.
//!
//! **The amplifier is in series and there is no loop for it to be in.** The character
//! blocks sit *inside* the feedback path, which is right where the repeats are the point:
//! each pass takes the medium again (`dsp-core/src/controls/character/README.md`). Nothing circulates here, so
//! "inside" has no meaning — the block is simply the stage after the oscillator, which is
//! also where an amplifier is in the thing being modelled. The oscillator in front of it
//! rather than behind is what makes Character something the tremolo *does*: the cycle
//! drives the signal into the amplifier and back out, so the loud half of the cycle is
//! dirtier than the quiet half. Behind it, the drive would be a static colour with a
//! level wobbling after it.
//!
//! **Mix and Depth are the same control while the path is linear**, exactly, and
//! `mix_is_exactly_depth_while_the_path_is_linear` is the arithmetic made checkable. Both
//! are on the panel because the amplifier is what separates them: a saturator flattens the
//! loud half of the cycle, so what comes back from the wet path is no longer a scaled copy
//! of the dry, and blending it is no longer a depth change.
//!
//! `README.md` carries the reasoning at length. Issue #71 is the
//! ticket, and ADR-0053 and issue #74 are why the presets are a local table.

mod cycle;
pub(crate) mod help;
mod presets;
#[cfg(test)]
mod tests;

pub use cycle::{cycle_setting, gain_trace, CycleSetting, GainTrace, MEDIA, SCOPE_CYCLES};
pub use presets::{Preset, PRESETS};

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    baseview, create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, Frame,
    NiceEguiApp, RepaintNotifier,
};
use std::num::NonZeroU32;
use std::sync::Arc;

use crate::editor::KNOB_WIDTH;
use crate::editor::{
    choice, chrome, grid_row, knob, knob_enabled, knob_switched, knobs, scope, section, title,
    user_bank_row, Trace, UserBank,
};
use crate::params::GAIN_SMOOTH_MS;
use crate::units::{set_host_tempo, TempoDivision, DEFAULT_TEMPO, HALF_TURN_DEGREES};
use crate::VENDOR_NAME;
use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::effects::tremolo::{DEFAULT_CROSSOVER_HZ, MAX_RATE_HZ};
use dsp_core::{Character, DenormalGuard, LfoShape, OnePoleLp, Tremolo};
use std::sync::atomic::AtomicU32;

/// The name on the panel and the name the host lists, which are one fact.
const TITLE: &str = "BitShop Tremolo";

/// How small the window may be dragged. Below this the scope starts to clip.
pub(crate) const MIN_SIZE: egui::Vec2 = egui::Vec2::new(720.0, 500.0);

/// The window this front end opens at, for `cargo xtask render` and the glyph test, which
/// need a size without building a window to ask one.
pub fn size() -> (u32, u32) {
    crate::headless::FrontEnd::Tremolo.measured_size()
}

/// How long the dry/wet blend takes to follow the control, in milliseconds.
const MIX_SMOOTH_MS: f32 = 20.0;

/// The damping the signal runs at before a medium darkens it.
///
/// Open, so that a figure under Nyquist with no medium chosen is not a tone control
/// nobody asked for. The Modulation front end names the same constant for the same reason.
const BASE_DAMPING_HZ: f32 = 20_000.0;

/// The scope's box, in points.
///
/// Wide, because two cycles of a rhythm need room to read as two, and because this is the
/// one part of the panel that says what the other four controls add up to. The figure is
/// not a taste: it is what makes the Shape panel's edges line up with the row of sections
/// above it, and `the_scope_is_as_wide_as_the_row_of_sections_above_it` is both where it
/// came from and what holds it there. Changing a knob in that row moves this number, and
/// the test says by how much.
const SCOPE_WIDTH: f32 = 881.0;
const SCOPE_HEIGHT: f32 = 240.0;

/// Between the picture and the knobs under it. The scope draws its own border, so without
/// this the dials sit against it and read as part of the frame.
const SCOPE_KNOB_GAP: f32 = 10.0;

/// How many knobs sit under the scope, so the centring arithmetic has a name for the thing
/// it is halving rather than a bare four.
const SHAPE_KNOBS: usize = 4;

/// Which machine the signal is pretending to have come through.
///
/// Its own enumeration rather than [`crate::Device`], which has no Clean: Clean here is
/// the absence of a medium rather than a medium of its own, so it has no core flavour to
/// map onto. The Modulation front end keeps a list of its own for the same reason and the
/// two differ, which is the point — nothing in `front/` is shared, and a front end that
/// wants a control another one has reaches *down* for it.
///
/// All five amplifiers and media are offered, including the bucket brigade, whose clock
/// coupling and register wobble both need a delay line to be on and so are simply absent
/// here. What is left of it is the drive and the compander, and whether that is still a
/// sound of its own is a measurement rather than an opinion:
/// `every_medium_measures_apart_from_the_others_without_a_line` is it.
#[derive(Enum, Debug, PartialEq, Eq, Clone, Copy)]
pub enum Medium {
    #[name = "Clean"]
    Clean,
    #[name = "BBD"]
    Bbd,
    #[name = "Dig"]
    Dig,
    #[name = "Tape"]
    Tape,
    #[name = "Tube"]
    Tube,
    #[name = "Solid"]
    Solid,
}

impl Medium {
    /// The core flavour this stands for, and `None` for the one that stands for nothing.
    pub fn to_core(self) -> Option<Flavour> {
        match self {
            Medium::Clean => None,
            Medium::Bbd => Some(Flavour::Analog),
            Medium::Dig => Some(Flavour::Digital),
            Medium::Tape => Some(Flavour::Tape),
            Medium::Tube => Some(Flavour::Tube),
            Medium::Solid => Some(Flavour::SolidState),
        }
    }

    /// The character this medium asks of the core, with Clean reaching a clean path
    /// through an amount of zero rather than through a sixth set of blocks.
    pub fn spine(self, amount: f32) -> CharacterSpine {
        match self.to_core() {
            Some(core) => CharacterSpine::new(core, amount),
            None => CharacterSpine::new(Flavour::Digital, 0.0),
        }
    }
}

#[derive(Params)]
pub struct TremoloParams {
    pub editor_state: Arc<EguiEditorState>,

    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "trsync"]
    pub sync: BoolParam,
    #[id = "trdiv"]
    pub rate_div: EnumParam<TempoDivision>,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "phase"]
    pub stereo_phase: FloatParam,
    #[id = "bands"]
    pub band_phase: FloatParam,
    #[id = "xover"]
    pub crossover: FloatParam,

    #[id = "shapeax"]
    pub shape: FloatParam,
    #[id = "skew"]
    pub skew: FloatParam,
    #[id = "bias"]
    pub bias: FloatParam,
    #[id = "jitter"]
    pub jitter: FloatParam,

    #[id = "medium"]
    pub medium: EnumParam<Medium>,
    #[id = "charact"]
    pub character: FloatParam,

    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "outgain"]
    pub output_gain: FloatParam,

    /// The last tempo the host reported, for the panel to draw a synced cycle with.
    #[persist = "tempo"]
    pub tempo: Arc<AtomicU32>,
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
                    max: MAX_RATE_HZ,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            sync: BoolParam::new("Trem Sync", false),
            rate_div: EnumParam::new("Trem Div", TempoDivision::Quarter),

            depth: FloatParam::new("Trem Depth", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            // Half a turn is the two channels in opposition, which is an auto-pan rather
            // than a tremolo: the same control reaching a different effect, so the range
            // goes all the way there deliberately.
            stereo_phase: FloatParam::new(
                "Trem Stereo",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // The other offset, and the one that reaches a different effect rather than a
            // different placement of this one. Half a turn is the two bands in
            // opposition, which is a harmonic tremolo: the balance between them swings
            // while the level barely moves. Degrees, as Stereo is, because the two are
            // the same quantity about different things.
            band_phase: FloatParam::new(
                "Trem Bands",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: HALF_TURN_DEGREES,
                },
            )
            .with_unit(" \u{b0}")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // Skewed, because where a crossover is heard is a ratio and not a distance:
            // the step from 200 to 400 Hz moves the sound far more than 2 to 2.2 kHz.
            crossover: FloatParam::new(
                "Trem Split",
                DEFAULT_CROSSOVER_HZ,
                FloatRange::Skewed {
                    min: 100.0,
                    max: 3_000.0,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            // The axis, with the three named shapes as places to stand on it: -1
            // triangle, 0 sine, +1 square. A knob and not a menu, because the places
            // between them are the point. The readout names a landmark when it is
            // standing on one, so the panel can still say "Sine".
            shape: FloatParam::new(
                "Trem Shape",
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

            // On a delay this decides which way a sweep leans. On a gain it is the
            // difference between a shape that opens quickly and shuts slowly and one that
            // does the reverse, which is most of what separates one tremolo circuit from
            // another: an optical cell dies faster than it recovers, and a bias-wobble
            // stage does neither.
            skew: FloatParam::new(
                "Trem Skew",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // Which end of the cycle the gain loiters at. Positive is mostly open and
            // dips; negative is mostly shut and pulses. It does not widen the excursion,
            // and what that costs is in `Tremolo::set_bias`.
            bias: FloatParam::new(
                "Trem Bias",
                0.0,
                FloatRange::Linear {
                    min: -1.0,
                    max: 1.0,
                },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(2)),

            // A blend into the cycle and not an addition to it: at one there is no
            // oscillator left and the gain wanders on its own.
            jitter: FloatParam::new(
                "Trem Jitter",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            medium: EnumParam::new("Trem Medium", Medium::Clean),

            character: FloatParam::new(
                "Trem Character",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_unit(" %")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            mix: FloatParam::new("Trem Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(MIX_SMOOTH_MS))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),

            tempo: Arc::new(AtomicU32::new(DEFAULT_TEMPO.to_bits())),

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

pub struct BitShopTremolo {
    params: Arc<TremoloParams>,
    tremolo: Tremolo,
    /// The amplifier the cycle drives, per channel inside one block. Stateful — a valve
    /// blocks and recovers — so it is held rather than rebuilt, and reset with the rest.
    character: Character,
    /// The medium's own loss, which a bare block has nowhere to put: `apply_to_block`
    /// hands back the scale and this is the filter it scales. One pole, matching the
    /// delay's own damping, so a medium is one thing and not two slopes.
    medium_lp: [OnePoleLp; 2],
    medium_lp_hz: f32,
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
            character: Character::with_sample_rate(sample_rate),
            medium_lp: [OnePoleLp::new(BASE_DAMPING_HZ, sample_rate); 2],
            medium_lp_hz: BASE_DAMPING_HZ,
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
        self.character.set_sample_rate(buffer_config.sample_rate);
        // Forced out of step so the first block redesigns the filter at the new rate: the
        // coefficient held here was computed against whatever rate came before.
        self.medium_lp_hz = f32::NAN;
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.dry.0.resize(max_block, 0.0);
        self.dry.1.resize(max_block, 0.0);
        true
    }

    fn reset(&mut self) {
        self.tremolo.reset();
        self.character.reset();
        for f in &mut self.medium_lp {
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
        // The same refusal the FDN front end makes, for the same reason: a block over the
        // negotiated maximum is a host bug, and indexing past the end on the audio thread
        // would take the DAW with it.
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // Before `cycle_setting`, which reads it back out when Sync is on, as the panel
        // does: one tempo, so the drawn cycle and the played one cannot differ.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );

        let s = cycle_setting(&p);
        cycle::configure(&mut self.tremolo, &s);

        // The medium, on the way out. There is no loop for any of it to be inside, so the
        // block is the stage after the oscillator and the loss is the filter after that:
        // see the module header for why the oscillator is in front rather than behind.
        let settings = s.spine.apply_to_block(&mut self.character);
        let medium_hz = BASE_DAMPING_HZ * settings.damping_scale;
        if medium_hz != self.medium_lp_hz {
            self.medium_lp_hz = medium_hz;
            for f in &mut self.medium_lp {
                f.set_cutoff(medium_hz, self.sample_rate);
            }
        }
        // Stepped over outright at the ends of their ranges, so "off" is off rather than
        // nearly off. `Engine::run` does the same and for the same reason: a stage nobody
        // asked for should cost nothing *and* change nothing, down to the last bit.
        let medium_on = medium_hz < BASE_DAMPING_HZ;
        let amp_on = !self.character.is_bypassed();

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);

        self.tremolo.process_in_place(left, right);

        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if amp_on {
                wl = self.character.process(0, wl);
                wr = self.character.process(1, wr);
            }
            if medium_on {
                wl = self.medium_lp[0].process(wl);
                wr = self.medium_lp[1].process(wr);
            }
            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (self.dry.0[k] * (1.0 - mix) + wl * mix) * gain;
            right[k] = (self.dry.1[k] * (1.0 - mix) + wr * mix) * gain;
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopTremolo {
    const CLAP_ID: &'static str = "dev.bitshop.tremolo";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Stereo tremolo and auto-pan, through an amplifier");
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
    gui: Option<GuiContext>,
    /// Which preset the picker is showing, if the patch is still that preset. Editor
    /// state rather than a parameter, for the reason `modulation::ModulationApp` gives.
    preset: Option<usize>,
    /// The player's own presets, which are files rather than a table in the source
    /// and so keep their own listing. Editor state for the same reason `preset` is.
    bank: UserBank,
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
        panel(
            ui,
            &self.params,
            &gui.param_setter(),
            &mut self.preset,
            &mut self.bank,
        );
    }
}

/// The panel itself, taking only what it draws from.
///
/// Separate from `ui` because `ui` is handed a `baseview::Frame`, which wraps a live window
/// and cannot be built off one, so a panel that is reachable without a host has to be
/// reachable without that argument. This is what `cargo xtask render` and the glyph test
/// run — the panel that ships, not a copy of it.
pub fn panel(
    ui: &mut egui::Ui,
    p: &TremoloParams,
    setter: &ParamSetter,
    preset: &mut Option<usize>,
    bank: &mut UserBank,
) -> egui::Vec2 {
    chrome(ui, "bitshop-tremolo", MIN_SIZE, |ui| {
        title(ui, TITLE, |ui| {
            preset_row(ui, p, setter, preset);
            // Beside the factory picker, not under it: they answer the same question,
            // and a player looking for "where are my presets" looks where presets are.
            user_bank_row(ui, bank, &[p as &dyn Params], &[], setter);
        });

        ui.horizontal_top(|ui| {
            section(ui, "Tremolo", None, |ui| {
                knobs(ui, |ui| {
                    knob_switched(ui, "Rate", &p.rate, &p.rate_div, &p.sync, setter);
                    knob(ui, "Depth", &p.depth, setter);
                    knob(ui, "Stereo", &p.stereo_phase, setter);
                });
            });
            // Its own section rather than two more knobs beside Rate and Depth: these
            // two are about how the signal is divided before the cycle reaches it, and
            // the three to the left are about the cycle itself.
            section(ui, "Bands", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Bands", &p.band_phase, setter);
                    // One band and the crossover decides nothing, which the component
                    // makes literally true by never running the filter.
                    let split = p.band_phase.value() > 0.0;
                    knob_enabled(ui, "Split", &p.crossover, setter, split);
                });
            });
            section(ui, "Medium", None, |ui| {
                ui.horizontal_top(|ui| {
                    choice(ui, "Flavour", &p.medium, setter);
                    // Clean is no medium at all, so Character has nothing to drive.
                    let has_medium = p.medium.value() != Medium::Clean;
                    knob_enabled(ui, "Character", &p.character, setter, has_medium);
                });
            });
            section(ui, "Output", None, |ui| {
                knobs(ui, |ui| {
                    knob(ui, "Mix", &p.mix, setter);
                    knob(ui, "Gain", &p.output_gain, setter);
                });
            });
        });

        // One panel, not two. The picture and these four knobs are the same subject: the
        // knobs say what the cycle's shape is and the picture says what that looks like,
        // and a frame between them would make the picture read as a readout belonging to
        // nothing in particular.
        section(ui, "Shape", None, |ui| {
            ui.vertical(|ui| {
                let trace = gain_trace(&cycle_setting(p));
                // The first curve is the subject and the rest are context, so they fade
                // rather than compete. There are as many as there are *different* gains:
                // with the sides together and one band there is one, and a second curve
                // drawn exactly under the first would say otherwise.
                let traces: Vec<Trace<'_>> = trace
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, points)| Trace {
                        points,
                        weight: 1.0 - 0.2 * i as f32,
                    })
                    .collect();
                scope(
                    ui,
                    egui::vec2(SCOPE_WIDTH, SCOPE_HEIGHT),
                    &traces,
                    // Fixed at the whole of the gain's range rather than fitted to the
                    // trace. A box that auto-ranged would make every depth fill it
                    // equally, which is to say the Depth knob would change the numbers
                    // beside the picture and nothing inside it.
                    (0.0, 1.0),
                    trace.mean,
                    trace.cycle_ms * cycle::SCOPE_CYCLES as f32,
                    "",
                );
                ui.add_space(SCOPE_KNOB_GAP);
                let lead = (SCOPE_WIDTH - SHAPE_KNOBS as f32 * KNOB_WIDTH) * 0.5;
                grid_row(ui, lead.max(0.0), |ui| {
                    knob(ui, "Shape", &p.shape, setter);
                    knob(ui, "Skew", &p.skew, setter);
                    knob(ui, "Bias", &p.bias, setter);
                    knob(ui, "Jitter", &p.jitter, setter);
                });
            });
        });
    })
}

/// The picker, showing the loaded preset for as long as the patch is still that preset.
///
/// `showing` is read back through [`Preset::still_applies`] rather than trusted, so the
/// name disappears the moment any control the preset set is moved. Clearing it on an edit
/// needs no hook in the knobs: the check is a comparison, and the picker is redrawn every
/// frame anyway.
fn preset_row(
    ui: &mut egui::Ui,
    p: &TremoloParams,
    setter: &ParamSetter,
    showing: &mut Option<usize>,
) {
    if showing.is_some_and(|i| !PRESETS[i].still_applies(p)) {
        *showing = None;
    }

    ui.label("Presets");
    egui::ComboBox::from_id_salt("tremolo-presets")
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

pub fn create(params: Arc<TremoloParams>) -> Option<EguiEditor<TremoloApp>> {
    create_egui_editor(
        params.editor_state.clone(),
        RepaintNotifier::new(),
        EguiNiceSettings::default().with_resize_hint(
            nice_plug::prelude::ResizeHint::resizable()
                .with_min_logical_size(LogicalSize::new(MIN_SIZE.x, MIN_SIZE.y)),
        ),
        TremoloApp {
            params,
            gui: None,
            preset: None,
            bank: UserBank::new("tremolo"),
        },
    )
}
