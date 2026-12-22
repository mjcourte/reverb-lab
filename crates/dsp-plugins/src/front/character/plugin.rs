//! The plugin: what the host loads, and what it does to a block.

use super::chain::Chain;
use super::panel::{create, CharacterApp};
use super::params::CharacterParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::DenormalGuard;
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Character";

pub struct BitShopCharacter {
    params: Arc<CharacterParams>,
    fault: Fault,
    balance: Balance,
    chain: Chain,
}

impl Default for BitShopCharacter {
    fn default() -> Self {
        Self {
            params: Arc::new(CharacterParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            chain: Chain::new(48_000.0),
        }
    }
}

impl Plugin for BitShopCharacter {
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

    type Editor = EguiEditor<CharacterApp>;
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
        self.chain.prepare(buffer_config.sample_rate);
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.chain.reset();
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

impl Contained for BitShopCharacter {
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
        self.chain.set(p.medium.value(), p.character.value());

        for mut frame in buffer.iter_samples() {
            let mut channels = frame.iter_mut();
            let (Some(l), Some(r)) = (channels.next(), channels.next()) else {
                continue;
            };
            let (wl, wr) = self.chain.process(*l, *r);
            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            *l = (*l * (1.0 - mix) + wl * mix) * gain;
            *r = (*r * (1.0 - mix) + wr * mix) * gain;
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopCharacter {
    const CLAP_ID: &'static str = "dev.bitshop.character";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Tape, bucket brigade, converter, valve or transistor, on its own");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Distortion,
    ];
}

impl Vst3Plugin for BitShopCharacter {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopCharactr1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}
