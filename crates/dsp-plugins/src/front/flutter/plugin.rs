//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, FlutterApp};
use super::params::FlutterParams;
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
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _denormals = DenormalGuard::new();

        self.balance.observe_input(buffer);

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
        p.meters.output.feed(
            peak,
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
