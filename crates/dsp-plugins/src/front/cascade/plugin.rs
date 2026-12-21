//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, CascadeApp};
use super::params::CascadeParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::{
    erb_hz, Analysis, DenormalGuard, DensitySpine, Fdn, Lineage, Partials, Resonance,
    ResonanceDetector, Resynth, Sensitivity, StereoProcessor, Voiced, MAX_PARTIALS,
};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Cascade";

/// How often the bells are told what the tail holds, in samples. The Voicing's stride, for
/// its reason: a host block of 2048 would hold every bell still for 43 ms.
const STRIDE: usize = 64;

/// A bell's width against the ERB at its partial: a third, which is the detector's own bin
/// spacing and what `--bin lengthen` measured.
const BELL_ERBS: f32 = 1.0 / 3.0;

/// How long the voices go on being run once Voice Feedback reaches zero, so they glide out
/// rather than stop. Ten times the voices' own glide.
const RELEASE_SECS: f32 = 0.3;

pub struct BitShopCascade {
    params: Arc<CascadeParams>,
    fault: Fault,
    balance: Balance,
    network: Fdn,
    /// Listens to the network's output, so the bells stay on what still rings and let go
    /// when it falls under the floor. `dsp-core/src/fdn/README.md` has why the tail and
    /// not the input.
    detector: ResonanceDetector,
    partials: Partials,
    /// The partials as the network is told them, loudest first, so a crowded or full set
    /// of bells loses the quietest.
    wanted: [Resonance; MAX_PARTIALS],
    wet: [[f32; STRIDE]; 2],
    /// Sines at an interval of what the tail holds, fed back into the network with the
    /// input, and the bound that keeps each generation of them quieter than the last.
    resynth: Resynth,
    lineage: Lineage,
    tones: [Voiced; MAX_PARTIALS],
    /// What the network is fed: the input, with the voices added.
    feed: [[f32; STRIDE]; 2],
    voices: [[f32; STRIDE]; 2],
    /// Strides left to run the voices for: held full while Voice Feedback is up, and
    /// counting down from there, so at zero the voices cost nothing.
    release: usize,
    release_strides: usize,
    /// The size last handed to the network, because moving it re-chooses every delay
    /// length and is worth doing only when it moves.
    size: f32,
}

impl Default for BitShopCascade {
    fn default() -> Self {
        // At the rate a plugin assumes before a host states one, replaced in `activate`.
        let rate = 48_000.0;
        Self {
            params: Arc::new(CascadeParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            network: Fdn::new(rate),
            detector: ResonanceDetector::new(Analysis::default(), Sensitivity::default(), rate),
            partials: Partials::new(rate),
            wanted: [Resonance {
                id: 0,
                hz: 0.0,
                bandwidth_hz: 0.0,
                factor: 1.0,
            }; MAX_PARTIALS],
            wet: [[0.0; STRIDE]; 2],
            resynth: Resynth::new(rate),
            lineage: Lineage::new(),
            tones: [Voiced {
                id: 0,
                hz: 0.0,
                level_db: f32::NEG_INFINITY,
            }; MAX_PARTIALS],
            feed: [[0.0; STRIDE]; 2],
            voices: [[0.0; STRIDE]; 2],
            release: 0,
            release_strides: release_strides(rate),
            size: 0.0,
        }
    }
}

impl Plugin for BitShopCascade {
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

    type Editor = EguiEditor<CascadeApp>;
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
        // Rebuilt here, the one place allocation is allowed: the line lengths and the bin
        // count follow the rate.
        let mut network = Fdn::new(rate);
        // The dense end of the axis, as the Reverb's own network sits.
        DensitySpine::new(1.0).apply_to(&mut network);
        network.prepare(rate, buffer_config.max_buffer_size as usize);
        self.network = network;
        self.size = 0.0;
        self.detector = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), rate);
        self.partials = Partials::new(rate);
        self.resynth.prepare(rate);
        self.release_strides = release_strides(rate);
        self.silence_voices();
        self.params.meters.reset();
        self.balance.prepare(rate);
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.network.reset();
        self.detector.reset();
        self.partials.reset();
        self.silence_voices();
        self.params.meters.reset();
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

fn release_strides(rate: f32) -> usize {
    (RELEASE_SECS * rate / STRIDE as f32).ceil() as usize
}

impl BitShopCascade {
    /// No voices, nothing known of their lineage, and nothing left to feed back.
    fn silence_voices(&mut self) {
        self.resynth.reset();
        self.lineage.reset();
        self.voices = [[0.0; STRIDE]; 2];
        self.release = 0;
    }
}

impl Contained for BitShopCascade {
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
        self.network.set_t60(p.decay.value());
        self.network.set_damping_hz(p.damping.value());
        if p.size.value() != self.size {
            self.size = p.size.value();
            self.network.set_size(self.size);
        }
        let factor = p.length.value();
        let feedback = p.feedback.value();
        let semitones = p.interval.value().semitones();
        let ratio = (semitones / 12.0).exp2();
        // One interval, at the feedback as its gain; the component glides it when it moves.
        self.resynth.set_intervals(&[(semitones, feedback)]);

        let n = buffer.samples();
        let channels = buffer.as_slice();
        if channels.len() < 2 {
            return ProcessStatus::Normal;
        }
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        for (l, r) in left.chunks_mut(STRIDE).zip(right.chunks_mut(STRIDE)) {
            let m = l.len();
            let [wet_l, wet_r] = &mut self.wet;
            let (wet_l, wet_r) = (&mut wet_l[..m], &mut wet_r[..m]);
            if feedback > 0.0 {
                self.release = self.release_strides;
            }
            let voicing = self.release > 0;
            if voicing {
                // The voices for this stride, from the partials the last one found, each
                // placed where its partial sits in the tail. Then fed in with the input.
                let [vl, vr] = &mut self.voices;
                let (vl, vr) = (&mut vl[..m], &mut vr[..m]);
                self.resynth.process_stereo(true, vl, vr);
                let [fl, fr] = &mut self.feed;
                for k in 0..m {
                    fl[k] = l[k] + vl[k];
                    fr[k] = r[k] + vr[k];
                }
                self.network.process(&fl[..m], &fr[..m], wet_l, wet_r);
            } else {
                // Off, the network is fed the input itself, so this is the Cascade as it
                // was to the sample.
                self.network.process(l, r, wet_l, wet_r);
            }

            // What still rings, read off what the network just played. The bells it asks
            // for take hold on the next stride.
            self.detector.process(wet_l, wet_r);
            self.partials.update(&self.detector, m);
            let found = self.partials.partials();
            for (slot, q) in self.wanted.iter_mut().zip(found) {
                *slot = Resonance {
                    id: q.id,
                    hz: q.hz,
                    bandwidth_hz: erb_hz(q.hz) * BELL_ERBS,
                    factor,
                };
            }
            let count = found.len();
            let levels: [f32; MAX_PARTIALS] =
                std::array::from_fn(|k| found.get(k).map_or(f32::NEG_INFINITY, |q| q.level_db));
            let mut order: [usize; MAX_PARTIALS] = std::array::from_fn(|k| k);
            order[..count].sort_unstable_by(|&a, &b| levels[b].total_cmp(&levels[a]));
            self.network
                .set_resonances(order[..count].iter().map(|&k| self.wanted[k]));

            if voicing {
                // The same partials, loudest first, are what the voices sound next stride,
                // each bounded by what its parent sent if it is a child of one.
                self.resynth.listen(wet_l, wet_r);
                for (slot, &k) in self.tones.iter_mut().zip(&order[..count]) {
                    *slot = Voiced {
                        id: found[k].id,
                        hz: found[k].hz,
                        level_db: found[k].level_db,
                    };
                }
                let tones = &mut self.tones[..count];
                self.lineage.bound(tones, ratio, feedback);
                self.resynth.set_tones(tones.iter().copied());
                if feedback <= 0.0 {
                    self.release -= 1;
                    if self.release == 0 {
                        // Field by field: the wet buffers are still borrowed.
                        self.resynth.reset();
                        self.lineage.reset();
                        self.voices = [[0.0; STRIDE]; 2];
                    }
                }
            }

            for k in 0..m {
                let mix = p.mix.smoothed.next();
                let gain = p.output_gain.smoothed.next();
                l[k] = (l[k] * (1.0 - mix) + wet_l[k] * mix) * gain;
                r[k] = (r[k] * (1.0 - mix) + wet_r[k] * mix) * gain;
            }
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopCascade {
    const CLAP_ID: &'static str = "dev.bitshop.cascade";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A reverb whose own resonances ring longer than the rest of its tail");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Reverb,
    ];
}

impl Vst3Plugin for BitShopCascade {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopCascadeRv";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}
