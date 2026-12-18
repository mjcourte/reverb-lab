//! The plugin: what the host loads, and what it does to a block.

use super::notch::{configure, notch_setting};
use super::panel::{create, PhaserApp};
use super::params::PhaserParams;
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::units::{set_host_tempo, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::{DenormalGuard, Phaser};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Phaser";

pub struct BitShopPhaser {
    params: Arc<PhaserParams>,
    fault: Fault,
    balance: Balance,
    phase: Phaser,
}

impl Default for BitShopPhaser {
    fn default() -> Self {
        Self {
            params: Arc::new(PhaserParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            phase: Phaser::new(48_000.0),
        }
    }
}

impl Plugin for BitShopPhaser {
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

    type Editor = EguiEditor<PhaserApp>;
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
        self.phase.prepare(buffer_config.sample_rate);
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.phase.reset();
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

impl Contained for BitShopPhaser {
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

        let n = buffer.samples();
        let p = Arc::clone(&self.params);

        // Set once per block, as `Micropitch::set_mix` is in its own front end. Depth is a
        // knob rather than a swept control, so what a block boundary costs it is a step
        // the size of one gesture's worth of movement.
        //
        // The tempo first: `notch_setting` reads it back out when Sync is on, and so does
        // the panel, which is what keeps the drawn sweep and the played one the same.
        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        // Through `configure` rather than setter by setter, so the scope and the tests
        // drive the same cascade this does.
        configure(&mut self.phase, &notch_setting(&p));

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.phase.process_in_place(left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopPhaser {
    const CLAP_ID: &'static str = "dev.bitshop.phaser";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("An allpass cascade, whose notches sit where no delay can put them");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::PhaseVocoder,
    ];
}

impl Vst3Plugin for BitShopPhaser {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopPhaser001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}
