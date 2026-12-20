//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, SettleApp};
use super::params::SettleParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::{Analysis, DenormalGuard, ResonanceDetector, Sensitivity, Suppressor};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Settle";

pub struct BitShopSettle {
    params: Arc<SettleParams>,
    fault: Fault,
    balance: Balance,
    /// The deciding half and the acting half. Both are allocated in `activate`, because
    /// the bin count and the bell count follow the sample rate.
    detector: ResonanceDetector,
    suppressor: Suppressor,
    sample_rate: f32,
}

impl Default for BitShopSettle {
    fn default() -> Self {
        // At the rate a plugin assumes before a host states one. Every one of these is
        // replaced the moment it activates: a plugin that has never been activated has
        // processed nothing, so the only thing these have to be is finite.
        let rate = 48_000.0;
        let detector = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), rate);
        let suppressor = Suppressor::new(&detector, rate);
        Self {
            params: Arc::new(SettleParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            detector,
            suppressor,
            sample_rate: rate,
        }
    }
}

impl Plugin for BitShopSettle {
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

    type Editor = EguiEditor<SettleApp>;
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
        // Rebuilt rather than reconfigured: the span and the sharpness decide how many
        // bins and bells there are, and neither can change while audio runs. This is the
        // one place allocation is allowed.
        self.detector = ResonanceDetector::new(Analysis::default(), Sensitivity::default(), rate);
        self.suppressor = Suppressor::new(&self.detector, rate);
        self.sample_rate = rate;
        self.params.meters.reset();
        // The grid the panel draws its bars on, which is decided here and never moves
        // again while this rate holds.
        self.params
            .meters
            .bands
            .set_centres(self.suppressor.centres());
        self.balance.prepare(rate);
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.detector.reset();
        self.suppressor.reset();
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

impl Contained for BitShopSettle {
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
        self.suppressor.set_amount(p.amount.value());
        self.suppressor.set_speed(p.speed.value());
        // Passed as they stand, crossed or not. Low above High leaves every shoulder at
        // zero, so the plugin acts nowhere, which is the honest reading of a band with
        // nothing in it.
        self.suppressor.set_band((p.low.value(), p.high.value()));

        let n = buffer.samples();
        let channels = buffer.as_slice();
        if channels.len() < 2 {
            return ProcessStatus::Normal;
        }
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        // Analyse, then decide, then cut: the detector has to have heard the block before
        // the gains that act on it mean anything.
        self.detector.process(left, right);
        self.suppressor.drive(&self.detector, left, right);
        self.suppressor.process(left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        p.meters
            .bands
            .feed(self.suppressor.cut_db(), n, self.sample_rate);

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopSettle {
    const CLAP_ID: &'static str = "dev.bitshop.settle";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A resonance suppressor: two bounds, an amount, and a speed trim");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Equalizer,
    ];
}

impl Vst3Plugin for BitShopSettle {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopSettleRes";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}
