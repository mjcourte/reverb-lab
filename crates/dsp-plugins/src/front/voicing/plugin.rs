//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, VoicingApp};
use super::params::VoicingParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::units::InputMode;
use crate::VENDOR_NAME;
use dsp_core::{
    Analysis, DenormalGuard, DensitySpine, Fdn, Partials, ResonanceDetector, Resynth, Sensitivity,
    StereoProcessor, Voiced, MAX_INTERVALS,
};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Voicing";

/// How often the voices are told where the partials are, in samples.
///
/// Fixed here rather than left to the host's block, because a host block of 2048 would
/// hold every voice at one frequency for 43 ms and a glide would arrive as a staircase. At
/// 64 the steps are a millisecond and a third apart at 48 kHz, which is under the glide the
/// component smooths each one over. It is also the scratch buffer's length, so nothing
/// here is allocated on the audio thread.
const STRIDE: usize = 64;

/// The two rooms' sizes, left and right. Unequal, so a voice in the centre reaches the two
/// sides through different rooms and is heard wide rather than as one signal twice.
const ROOM_SIZES: [f32; 2] = [1.0, 1.13];

pub struct BitShopVoicing {
    params: Arc<VoicingParams>,
    fault: Fault,
    balance: Balance,
    /// The analysis, which listens to the input and never to the output, so the voices
    /// are fed forward and there is no loop here to keep stable.
    detector: ResonanceDetector,
    partials: Partials,
    resynth: Resynth,
    voices: ([f32; STRIDE], [f32; STRIDE]),
    /// What the voices are heard through, and the only way they are heard: a room for the
    /// left and a room for the right, each fed that side of the voices and heard on that
    /// side alone. Two and not one, because one network's feedback matrix places a held
    /// sine by its frequency and not by where it went in (`README.md`), so a pan into it
    /// means nothing. Fed the voices alone: the source passes beside them, so these are the
    /// voices' rooms and not a reverb on the input.
    rooms: [Fdn; 2],
    wet: [[f32; STRIDE]; 2],
    /// Each room's two outputs, before they are summed to its one side.
    room_out: [[f32; STRIDE]; 2],
}

impl Default for BitShopVoicing {
    fn default() -> Self {
        // At the rate a plugin assumes before a host states one, replaced in `activate`.
        let rate = 48_000.0;
        Self {
            params: Arc::new(VoicingParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            detector: ResonanceDetector::new(Analysis::default(), Sensitivity::default(), rate),
            partials: Partials::new(rate),
            resynth: Resynth::new(rate),
            voices: ([0.0; STRIDE], [0.0; STRIDE]),
            rooms: [Fdn::new(rate), Fdn::new(rate)],
            wet: [[0.0; STRIDE]; 2],
            room_out: [[0.0; STRIDE]; 2],
        }
    }
}

impl Plugin for BitShopVoicing {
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

    type Editor = EguiEditor<VoicingApp>;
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
        self.fault.clear();
        let rate = buffer_config.sample_rate;
        // Rebuilt rather than reconfigured: the bin count follows the rate. This is the one
        // place allocation is allowed.
        self.detector = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), rate);
        self.partials = Partials::new(rate);
        self.resynth.prepare(rate);
        self.rooms = ROOM_SIZES.map(|size| {
            let mut room = Fdn::new(rate);
            // The dense end of the axis, as the Cascade's and the Reverb's networks sit.
            DensitySpine::new(1.0).apply_to(&mut room);
            room.prepare(rate, buffer_config.max_buffer_size as usize);
            room.set_size(size);
            room
        });
        self.params.meters.reset();
        self.balance.prepare(rate);
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.detector.reset();
        self.partials.reset();
        self.resynth.reset();
        for room in &mut self.rooms {
            room.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        contain(self, buffer, context)
    }
}

impl Contained for BitShopVoicing {
    fn fault(&mut self) -> &mut Fault {
        &mut self.fault
    }

    fn play(
        &mut self,
        buffer: &mut Buffer,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        self.balance
            .observe_input(buffer, self.params.editor_state.is_open());

        let p = Arc::clone(&self.params);
        let intervals: [(f32, f32); MAX_INTERVALS] = p.intervals().map(|i| i.resolve());
        // All four every time, the silent ones included: the component glides a gain to
        // zero, and dropping a row from the list would cut it instead.
        self.resynth.set_intervals(&intervals);
        self.resynth.set_pans(&p.intervals().map(|i| i.pan.value()));
        let stereo = p.input.value() == InputMode::Stereo;
        for room in &mut self.rooms {
            room.set_t60(p.decay.value());
            room.set_damping_hz(p.damping.value());
        }

        let n = buffer.samples();
        let channels = buffer.as_slice();
        if channels.len() < 2 {
            return ProcessStatus::Normal;
        }
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        for (l, r) in left.chunks_mut(STRIDE).zip(right.chunks_mut(STRIDE)) {
            let m = l.len();
            // Heard before it is voiced: the partials this stride hands over are the ones
            // the detector has committed to by its end.
            self.detector.process(l, r);
            self.partials.update(&self.detector, m);
            self.resynth
                .set_tones(self.partials.partials().iter().map(|q| Voiced {
                    id: q.id,
                    hz: q.hz,
                    level_db: q.level_db,
                }));
            // One detector on the sum either way. In Stereo each voice also reads where its
            // own partial sits in the two sides, which is a few multiplies a voice and not a
            // second analysis.
            let (vl, vr) = (&mut self.voices.0[..m], &mut self.voices.1[..m]);
            if stereo {
                self.resynth.listen(l, r);
            }
            self.resynth.process_stereo(stereo, vl, vr);
            // Heard only through the rooms, never dry: each side of the voices into its own
            // room, mono, and that room's two outputs summed to its own side.
            for ((room, wet), side) in self.rooms.iter_mut().zip(&mut self.wet).zip([&*vl, &*vr]) {
                let [a, b] = &mut self.room_out;
                room.process(side, side, &mut a[..m], &mut b[..m]);
                for k in 0..m {
                    wet[k] = 0.5 * (a[k] + b[k]);
                }
            }

            // The source keeps its own image whatever the voices hear.
            let [wl, wr] = &self.wet;
            for k in 0..m {
                let mix = p.mix.smoothed.next();
                let gain = p.output_gain.smoothed.next();
                l[k] = (l[k] * (1.0 - mix) + wl[k] * mix) * gain;
                r[k] = (r[k] * (1.0 - mix) + wr[k] * mix) * gain;
            }
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopVoicing {
    const CLAP_ID: &'static str = "dev.bitshop.voicing";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Sines at four intervals from every partial the input holds, added to it");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::PitchShifter,
    ];
}

impl Vst3Plugin for BitShopVoicing {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopVoicingRs";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}
