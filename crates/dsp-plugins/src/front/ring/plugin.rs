//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, RingApp};
use super::params::{configure, RingParams};
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::units::{set_host_tempo, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::{DenormalGuard, RingMod};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Ring";

pub struct BitShopRing {
    params: Arc<RingParams>,
    fault: Fault,
    balance: Balance,
    ring: RingMod,
}

impl Default for BitShopRing {
    fn default() -> Self {
        Self {
            params: Arc::new(RingParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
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
        self.fault.clear();
        self.ring.prepare(buffer_config.sample_rate);
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.ring.reset();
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

impl Contained for BitShopRing {
    fn fault(&mut self) -> &mut Fault {
        &mut self.fault
    }

    fn play(
        &mut self,
        buffer: &mut Buffer,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        self.balance
            .observe_input(buffer, self.params.editor_state.is_open());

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

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopRing {
    const CLAP_ID: &'static str = "dev.bitshop.ring";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("One carrier, from slow tremolo to hard ring modulation");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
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
