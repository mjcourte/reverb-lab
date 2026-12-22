//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, FlutterApp};
use super::params::FlutterParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::{Compressor, DenormalGuard};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Flutter";

pub struct BitShopFlutter {
    params: Arc<FlutterParams>,
    fault: Fault,
    balance: Balance,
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
            fault: Fault::default(),
            balance: Balance::new(),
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
        self.fault.clear();
        self.comp.prepare(buffer_config.sample_rate);
        self.sample_rate = buffer_config.sample_rate;
        self.params.meters.reset();
        self.balance.prepare(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.comp.reset();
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

impl Contained for BitShopFlutter {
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

        let frames = buffer.samples();
        let channels = buffer.as_slice();
        if channels.len() < 2 {
            return ProcessStatus::Normal;
        }
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..frames], &mut right[0][..frames]);
        // The block at once, never a sample at a time: the sweep is read and the
        // oscillator advanced at the block's edges, so a per-sample path holds it still.
        self.comp.process_in_place(left, right);
        for k in 0..frames {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }
        // What the detector heard and the reduction in force when the block ends. The
        // reduction is the compressor's own, before Mix puts the dry back.
        p.meters.comp.feed(
            self.comp.key_level(),
            self.comp.gain_reduction_db(),
            frames,
            self.sample_rate,
        );

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopFlutter {
    const CLAP_ID: &'static str = "dev.bitshop.flutter";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A compressor with an oscillator inside its detector");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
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
