//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, MultitapApp};
use super::params::{multitap_setting, publish_time, MultitapParams};
use crate::containment::{contain, Contained, Fault};
use crate::meters::Balance;
use crate::params::taps::MAX_DELAY_SECS;
use crate::units::{set_host_tempo, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::dynamics::follower::Dynamics;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::util::lin_to_db;
use dsp_core::{Biquad, DenormalGuard, StereoDelay};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

/// The panel's name and the host's listing, which are one fact.
pub(super) const TITLE: &str = "BitShop Multitap Delay";

pub struct BitShopMultitap {
    /// Crate-visible for the reason the Lab's is: a preset loaded into the running plugin.
    pub(crate) params: Arc<MultitapParams>,
    fault: Fault,
    balance: Balance,
    delay: StereoDelay,
    duck: Dynamics,
    fed: (Vec<f32>, Vec<f32>),
    dry: (Vec<f32>, Vec<f32>),
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopMultitap {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: Arc::new(MultitapParams::default()),
            fault: Fault::default(),
            balance: Balance::new(),
            delay: StereoDelay::new(sample_rate, MAX_DELAY_SECS),
            duck: Dynamics::new(sample_rate),
            fed: (Vec::new(), Vec::new()),
            dry: (Vec::new(), Vec::new()),
            post_hp: [Biquad::default(), Biquad::default()],
            post_lp: [Biquad::default(), Biquad::default()],
            post_hp_hz: f32::NAN,
            post_lp_hz: f32::NAN,
            sample_rate,
        }
    }
}

impl Plugin for BitShopMultitap {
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

    type Editor = EguiEditor<MultitapApp>;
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
        self.delay.set_sample_rate(self.sample_rate, MAX_DELAY_SECS);
        self.duck.prepare(self.sample_rate);
        let n = (buffer_config.max_buffer_size as usize).max(1);
        for buf in [
            &mut self.fed.0,
            &mut self.fed.1,
            &mut self.dry.0,
            &mut self.dry.1,
        ] {
            buf.resize(n, 0.0);
        }
        self.balance.prepare(buffer_config.sample_rate);
        self.params.meters.reset();
        true
    }

    fn reset(&mut self) {
        self.balance.reset();
        self.params.meters.reset();
        self.delay.clear();
        self.duck.reset();
        for f in self.post_hp.iter_mut().chain(self.post_lp.iter_mut()) {
            f.reset();
        }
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

impl Contained for BitShopMultitap {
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
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        publish_time(&p);

        multitap_setting(&p).apply_to(&mut self.delay);

        self.duck.set_amount_db(p.duck_amount.value());
        self.duck.set_threshold_db(p.duck_threshold.value());
        self.duck
            .set_release_ms(p.duck_release.value(), self.sample_rate);

        let (hp_hz, lp_hz) = (p.post_highpass.value(), p.post_lowpass.value());
        if hp_hz != self.post_hp_hz {
            self.post_hp_hz = hp_hz;
            for f in &mut self.post_hp {
                f.set_highpass(hp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        if lp_hz != self.post_lp_hz {
            self.post_lp_hz = lp_hz;
            for f in &mut self.post_lp {
                f.set_lowpass(lp_hz, BUTTERWORTH_Q, self.sample_rate);
            }
        }
        let hp_on = hp_hz > POST_HP_MIN_HZ * 1.001;
        let lp_on = lp_hz < POST_LP_MAX_HZ * 0.999;
        if !hp_on {
            for f in &mut self.post_hp {
                f.reset();
            }
        }
        if !lp_on {
            for f in &mut self.post_lp {
                f.reset();
            }
        }

        let channels = p.input.value().to_core();

        let slice = buffer.as_slice();
        let (left, right) = slice.split_at_mut(1);
        let (left, right) = (&mut left[0][..n], &mut right[0][..n]);

        self.dry.0[..n].copy_from_slice(left);
        self.dry.1[..n].copy_from_slice(right);

        if channels.stereo_in() {
            self.fed.0[..n].copy_from_slice(&self.dry.0[..n]);
            self.fed.1[..n].copy_from_slice(&self.dry.1[..n]);
        } else {
            for k in 0..n {
                let mono = (self.dry.0[k] + self.dry.1[k]) * 0.5;
                self.fed.0[k] = mono;
                self.fed.1[k] = mono;
            }
        }

        self.delay
            .process(&self.fed.0[..n], &self.fed.1[..n], left, right);

        for k in 0..n {
            let (mut wl, mut wr) = (left[k], right[k]);
            if hp_on {
                wl = self.post_hp[0].process(wl);
                wr = self.post_hp[1].process(wr);
            }
            if lp_on {
                wl = self.post_lp[0].process(wl);
                wr = self.post_lp[1].process(wr);
            }
            let (wl, wr) = self
                .duck
                .process_sample(wl, wr, self.dry.0[k], self.dry.1[k]);

            let mix = p.mix.smoothed.next();
            let gain = p.output_gain.smoothed.next();
            left[k] = (self.dry.0[k] * (1.0 - mix) + wl * mix) * gain;
            right[k] = (self.dry.1[k] * (1.0 - mix) + wr * mix) * gain;
        }

        // What the ducker heard and what it did about it, taken at the end of the block.
        // The detector follows the dry whether or not Duck is up, so the key bar reads
        // while a player is still looking for the threshold.
        p.meters.duck.feed(
            self.duck.key_level(),
            lin_to_db(self.duck.gain()),
            n,
            self.sample_rate,
        );

        self.balance.observe_output(buffer, &p.meters);

        ProcessStatus::Normal
    }
}

impl ClapPlugin for BitShopMultitap {
    const CLAP_ID: &'static str = "dev.bitshop.multitap";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("One delay line read from four placeable taps");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(crate::SUPPORT_URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopMultitap {
    /// Permanent, and never reused: a host keys a saved session on this, so a collision
    /// loads the wrong plugin's state into this one. New, because this plugin is new, the
    /// Delay kept its own when the taps left, since it is the one that was there.
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMultitap0";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}
