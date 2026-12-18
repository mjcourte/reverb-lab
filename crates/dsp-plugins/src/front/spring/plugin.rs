//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, SpringApp};
use super::params::SpringParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::{DenormalGuard, SpringTank};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Spring";

pub struct BitShopSpring {
    params: Arc<SpringParams>,
    fault: Fault,
    balance: Balance,
    tank: SpringTank,
}

impl Default for BitShopSpring {
    fn default() -> Self {
        Self {
            params: Arc::new(SpringParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            tank: SpringTank::new(48_000.0),
        }
    }
}

impl Plugin for BitShopSpring {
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

    type Editor = EguiEditor<SpringApp>;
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
        self.tank.prepare(buffer_config.sample_rate);
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.tank.reset();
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

impl Contained for BitShopSpring {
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
        self.tank.set_size(p.size.value());
        self.tank.set_drive(p.drive.value());
        self.tank.set_emphasis(p.emphasis.value());
        self.tank.set_mix(p.mix.value());

        for mut frame in buffer.iter_samples() {
            let mut channels = frame.iter_mut();
            let (Some(l), Some(r)) = (channels.next(), channels.next()) else {
                continue;
            };
            let (wl, wr) = self.tank.process(*l, *r);
            let gain = p.output_gain.smoothed.next();
            *l = wl * gain;
            *r = wr * gain;
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopSpring {
    const CLAP_ID: &'static str = "dev.bitshop.spring";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A spring tank, and the amplifier it sits in");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Reverb,
    ];
}

impl Vst3Plugin for BitShopSpring {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopSpringTnk";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}
