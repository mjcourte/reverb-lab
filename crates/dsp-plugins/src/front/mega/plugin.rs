//! The plugin: what the host loads, and what it does to a block.

use super::panel::{create, MegaApp};
use super::params::MegaParams;
use crate::front::multitap::{publish_engine_time, tap_engine_setting, MAX_DELAY_SECS};
use crate::meters::Balance;
use crate::units::{host_tempo, set_host_tempo, DEFAULT_TEMPO};
use crate::VENDOR_NAME;
use dsp_core::dynamics::follower::Dynamics;
use dsp_core::instrument::engine::{BUTTERWORTH_Q, POST_HP_MIN_HZ, POST_LP_MAX_HZ};
use dsp_core::util::lin_to_db;
use dsp_core::{Biquad, DenormalGuard, StereoDelay};
use nice_plug::prelude::*;
use nice_plug_egui::EguiEditor;
use std::num::NonZeroU32;
use std::sync::Arc;

pub(super) const TITLE: &str = "BitShop Mega Delay";

pub struct BitShopMega {
    params: Arc<MegaParams>,
    balance: Balance,
    delays: [StereoDelay; 2],
    duck: Dynamics,
    fed: (Vec<f32>, Vec<f32>),
    dry: (Vec<f32>, Vec<f32>),
    /// Engine B's wet, which cannot be written into the output buffer A already holds.
    wet_b: (Vec<f32>, Vec<f32>),
    /// The feedback share each engine routed to the other, and where the next block's
    /// goes. Double-buffered: both engines read the pair the previous block wrote, so a
    /// write must not land on a buffer the other has yet to read.
    cross_a: (Vec<f32>, Vec<f32>),
    cross_b: (Vec<f32>, Vec<f32>),
    next_a: (Vec<f32>, Vec<f32>),
    next_b: (Vec<f32>, Vec<f32>),
    post_hp: [Biquad; 2],
    post_lp: [Biquad; 2],
    post_hp_hz: f32,
    post_lp_hz: f32,
    sample_rate: f32,
}

impl Default for BitShopMega {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Self {
            params: Arc::new(MegaParams::default()),
            balance: Balance::new(),
            delays: [
                StereoDelay::new(sample_rate, MAX_DELAY_SECS),
                StereoDelay::new(sample_rate, MAX_DELAY_SECS),
            ],
            duck: Dynamics::new(sample_rate),
            fed: (Vec::new(), Vec::new()),
            dry: (Vec::new(), Vec::new()),
            wet_b: (Vec::new(), Vec::new()),
            cross_a: (Vec::new(), Vec::new()),
            cross_b: (Vec::new(), Vec::new()),
            next_a: (Vec::new(), Vec::new()),
            next_b: (Vec::new(), Vec::new()),
            post_hp: [Biquad::default(), Biquad::default()],
            post_lp: [Biquad::default(), Biquad::default()],
            post_hp_hz: f32::NAN,
            post_lp_hz: f32::NAN,
            sample_rate,
        }
    }
}

impl Plugin for BitShopMega {
    const NAME: &'static str = TITLE;
    const VENDOR: &'static str = VENDOR_NAME;
    const URL: &'static str = env!("CARGO_PKG_HOMEPAGE");
    const EMAIL: &'static str = "noreply@bitshop.dev";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = EguiEditor<MegaApp>;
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
        self.sample_rate = buffer_config.sample_rate;
        for d in &mut self.delays {
            d.set_sample_rate(self.sample_rate, MAX_DELAY_SECS);
        }
        self.duck.prepare(self.sample_rate);
        let n = (buffer_config.max_buffer_size as usize).max(1);
        for buf in [
            &mut self.fed.0,
            &mut self.fed.1,
            &mut self.dry.0,
            &mut self.dry.1,
            &mut self.wet_b.0,
            &mut self.wet_b.1,
            &mut self.cross_a.0,
            &mut self.cross_a.1,
            &mut self.cross_b.0,
            &mut self.cross_b.1,
            &mut self.next_a.0,
            &mut self.next_a.1,
            &mut self.next_b.0,
            &mut self.next_b.1,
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
        for d in &mut self.delays {
            d.clear();
        }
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
        let _denormals = DenormalGuard::new();

        self.balance.observe_input(buffer);

        let n = buffer.samples();
        if n > self.dry.0.len() {
            return ProcessStatus::Error("block larger than the negotiated maximum");
        }
        let p = Arc::clone(&self.params);

        set_host_tempo(
            &p.tempo,
            context.transport().tempo.unwrap_or(DEFAULT_TEMPO as f64) as f32,
        );
        let bpm = host_tempo(&p.tempo);
        publish_engine_time(&p.a, bpm);
        publish_engine_time(&p.b, bpm);

        let channels = p.input.value().to_core();
        tap_engine_setting(&p.a, &p.medium, &p.sweep, Some(&p.a_cross), bpm)
            .apply_to(&mut self.delays[0]);
        tap_engine_setting(&p.b, &p.medium, &p.sweep, Some(&p.b_cross), bpm)
            .apply_to(&mut self.delays[1]);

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

        // Both engines read the same feed: parallel, because a figure against a figure is
        // the point and a chain would make B a treatment of A.
        //
        // What they do share is a feedback share. Each tap's Cross is weighed in the same
        // sum as its Send, so what crosses is taken out of what circulates here rather
        // than added on top, and it joins the other engine's feedback write rather than
        // its input. The pair is then one two-line matrix whose column sums are still
        // Feedback, which is why no setting of these eight knobs can run away on its own
        // (`dsp-core/src/primitives/multitap/README.md`).
        //
        // The buses are a block old. A sample-accurate exchange would need the two engines
        // to be one object, and that object is the network this project already has, which
        // is the generalisation, not this.
        // Double-buffered because each engine reads what the *other* wrote last block, so
        // the first engine's write must not land on the buffer the second has yet to read.
        self.delays[0].process_crossed(
            &self.fed.0[..n],
            &self.fed.1[..n],
            Some((&self.cross_b.0[..n], &self.cross_b.1[..n])),
            left,
            right,
            Some((&mut self.next_a.0[..n], &mut self.next_a.1[..n])),
        );
        self.delays[1].process_crossed(
            &self.fed.0[..n],
            &self.fed.1[..n],
            Some((&self.cross_a.0[..n], &self.cross_a.1[..n])),
            &mut self.wet_b.0[..n],
            &mut self.wet_b.1[..n],
            Some((&mut self.next_b.0[..n], &mut self.next_b.1[..n])),
        );
        std::mem::swap(&mut self.cross_a, &mut self.next_a);
        std::mem::swap(&mut self.cross_b, &mut self.next_b);

        for k in 0..n {
            let (ga, gb) = (p.level_a.smoothed.next(), p.level_b.smoothed.next());
            let (mut wl, mut wr) = (
                left[k] * ga + self.wet_b.0[k] * gb,
                right[k] * ga + self.wet_b.1[k] * gb,
            );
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

impl ClapPlugin for BitShopMega {
    const CLAP_ID: &'static str = "dev.bitshop.mega";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Two tap engines in parallel, each with its own time and its own grid");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Delay,
    ];
}

impl Vst3Plugin for BitShopMega {
    const VST3_CLASS_ID: [u8; 16] = *b"BitShopMegaDelay";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}
