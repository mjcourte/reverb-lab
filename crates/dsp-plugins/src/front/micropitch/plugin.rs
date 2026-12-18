//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, MicropitchApp};
use super::params::MicropitchParams;
use super::voices::{configure, voice_setting};
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::VENDOR_NAME;
use dsp_core::{DenormalGuard, Micropitch};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Micropitch";

pub struct BitShopMicropitch {
    params: Arc<MicropitchParams>,
    fault: Fault,
    balance: Balance,
    micropitch: Micropitch,
    /// The input, copied so the component can read it while writing the host's buffer.
    /// `Micropitch::process` is not in-place, and allocating here rather than on the audio
    /// thread is `dsp-core`'s contract holding in this crate's buffers too.
    scratch: (Vec<f32>, Vec<f32>),
    sample_rate: f32,
}

impl Default for BitShopMicropitch {
    fn default() -> Self {
        let sample_rate = 48_000.0;
        Self {
            params: Arc::new(MicropitchParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            micropitch: Micropitch::new(sample_rate),
            scratch: (Vec::new(), Vec::new()),
            sample_rate,
        }
    }
}

impl Plugin for BitShopMicropitch {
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

    type Editor = EguiEditor<MicropitchApp>;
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
        self.sample_rate = buffer_config.sample_rate;
        self.micropitch.prepare(buffer_config.sample_rate);
        let max_block = (buffer_config.max_buffer_size as usize).max(1);
        self.scratch.0.resize(max_block, 0.0);
        self.scratch.1.resize(max_block, 0.0);
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.micropitch.clear();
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

impl Contained for BitShopMicropitch {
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

        let n = buffer.samples();
        if n > self.scratch.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        // Through the same call the picture is drawn from, so the two cannot drift.
        configure(&mut self.micropitch, &voice_setting(&p));

        let channels = buffer.as_slice();
        let (left, right) = channels.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.scratch.0[..n].copy_from_slice(left);
        self.scratch.1[..n].copy_from_slice(right);
        self.micropitch
            .process(&self.scratch.0[..n], &self.scratch.1[..n], left, right);

        for k in 0..n {
            let gain = p.output_gain.smoothed.next();
            left[k] *= gain;
            right[k] *= gain;
        }

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopMicropitch {
    const CLAP_ID: &'static str = "dev.bitshop.micropitch";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A few cents of detune, opposite on each side");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::PitchShifter,
    ];
}

impl Vst3Plugin for BitShopMicropitch {
    // Exactly 16 bytes, stable forever, and distinct from every other plugin this crate
    // exports: `every_exported_plugin_has_an_identity_of_its_own` is what enforces the last.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMicroPtch";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}
