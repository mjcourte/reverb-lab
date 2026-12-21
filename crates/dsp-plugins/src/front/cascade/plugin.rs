//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, CascadeApp};
use super::params::CascadeParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::{
    erb_hz, Analysis, DenormalGuard, DensitySpine, Fdn, Partials, Resonance, ResonanceDetector,
    Sensitivity, StereoProcessor, MAX_PARTIALS,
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
        self.params.meters.reset();
        self.balance.prepare(rate);
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.network.reset();
        self.detector.reset();
        self.partials.reset();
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
            self.network.process(l, r, wet_l, wet_r);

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
