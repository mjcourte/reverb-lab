//! The plugin the host loads.

use super::panel::{create, CascadeApp};
use super::params::CascadeParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::{
    DenormalGuard, DensitySpine, Fdn, StereoProcessor, TailLoop, VOICE_STRIDE as STRIDE,
};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Cascade";

pub struct BitShopCascade {
    params: Arc<CascadeParams>,
    fault: Fault,
    balance: Balance,
    network: Fdn,
    /// Listens to the network's output, so the bells stay on what still rings and let go
    /// when it falls under the floor, and feeds the voices back. `dsp-core/src/fdn/README.md`
    /// has why the tail and not the input.
    tail_loop: TailLoop,
    /// What the network is fed: the input, with the voices added.
    feed: [[f32; STRIDE]; 2],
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
            tail_loop: TailLoop::new(rate),
            feed: [[0.0; STRIDE]; 2],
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
        self.tail_loop.prepare(rate);
        self.params.meters.reset();
        self.balance.prepare(rate);
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.network.reset();
        self.tail_loop.reset();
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
        self.tail_loop.set(
            p.length.value(),
            p.feedback.value(),
            p.interval.value().semitones(),
        );

        let n = buffer.samples();
        let channels = buffer.as_slice();
        if channels.len() < 2 {
            return ProcessStatus::Normal;
        }
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        // A stride a chunk, the last of a block included, so each chunk is committed whole.
        for (l, r) in left.chunks_mut(STRIDE).zip(right.chunks_mut(STRIDE)) {
            let m = l.len();
            let [feed_l, feed_r] = &mut self.feed;
            let (feed_l, feed_r) = (&mut feed_l[..m], &mut feed_r[..m]);
            feed_l.copy_from_slice(l);
            feed_r.copy_from_slice(r);
            // The voices the last stride found, fed in with the input.
            self.tail_loop.voice(feed_l, feed_r);
            let [wet_l, wet_r] = &mut self.wet;
            let (wet_l, wet_r) = (&mut wet_l[..m], &mut wet_r[..m]);
            self.network.process(feed_l, feed_r, wet_l, wet_r);
            // What still rings, read off what the network just played. The bells and the
            // voices it asks for take hold on the next stride.
            self.tail_loop.listen(wet_l, wet_r);
            self.tail_loop.commit(&mut self.network);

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
