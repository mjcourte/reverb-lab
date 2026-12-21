//! The host stand-in that runs a front end's own `process`.
//!
//! The other half of this folder draws a panel without a host and this half plays audio
//! through one. The `Plugin::process` that runs is the one that ships, meters, smoothers
//! and all, which is what makes a figure taken here the one a player pays.

use nice_plug::context::process::SendEventError;
use nice_plug::prelude::*;
use std::cell::Cell;
use std::sync::Arc;

/// A transport, nothing to send, and the latency the plugin last reported.
///
/// A real host compensates by that figure, so it is the one thing a plugin tells this side
/// that a test can hold it to. Both contexts write it, because a front end may report from
/// `activate` or from a block.
struct StubHost {
    transport: Transport,
    latency: Cell<u32>,
}

impl<P: Plugin> ActivateContext<P> for StubHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _task: P::BackgroundTask) {}
    fn set_latency_samples(&self, samples: u32) {
        self.latency.set(samples);
    }
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

impl<P: Plugin> ProcessContext<P> for StubHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _task: P::BackgroundTask) {}
    fn execute_gui(&self, _task: P::BackgroundTask) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<P>> {
        None
    }
    fn try_send_event(
        &mut self,
        _event: PluginNoteEvent<P>,
    ) -> Result<(), (PluginNoteEvent<P>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, samples: u32) {
        self.latency.set(samples);
    }
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

/// A stereo block and the [`Buffer`] that points at it, allocated once.
///
/// Reused rather than built per block, as a host's wrapper reuses its own, so loading one
/// never reaches the allocator.
pub struct StereoBlock {
    left: Vec<f32>,
    right: Vec<f32>,
    buffer: Buffer<'static>,
}

impl StereoBlock {
    pub fn new(max_block: usize) -> Self {
        let mut buffer = Buffer::default();
        // Safe: no slice is stored, only room for two.
        unsafe { buffer.set_slices(0, |slices| slices.reserve(2)) };
        Self {
            left: vec![0.0; max_block],
            right: vec![0.0; max_block],
            buffer,
        }
    }

    /// Copy a block in and lend it to `f`. Panics on a block longer than `max_block`.
    pub fn with<R>(&mut self, left: &[f32], right: &[f32], f: impl FnOnce(&mut Buffer) -> R) -> R {
        let n = left.len();
        self.left[..n].copy_from_slice(left);
        self.right[..n].copy_from_slice(right);
        let (l, r) = (self.left.as_mut_ptr(), self.right.as_mut_ptr());
        // Safe: both vectors hold `n` samples, checked by the copies above, and neither is
        // touched while `f` has the buffer. The lifetime is stretched only for that call,
        // since `f` cannot name it and the next load replaces both slices.
        unsafe {
            self.buffer.set_slices(n, |slices| {
                slices.clear();
                slices.push(std::slice::from_raw_parts_mut(l, n));
                slices.push(std::slice::from_raw_parts_mut(r, n));
            });
        }
        f(&mut self.buffer)
    }

    /// What the last block holds, processed if `f` processed it.
    pub fn samples(&self) -> (&[f32], &[f32]) {
        let n = self.buffer.samples();
        (&self.left[..n], &self.right[..n])
    }
}

/// One front end, activated and ready to play, with its editor closed.
pub struct Rig<P: Plugin> {
    plugin: P,
    /// Holds the parameters alive for as long as the pointers into them.
    _params: Arc<dyn Params>,
    by_id: Vec<(String, ParamPtr)>,
    host: StubHost,
    block: StereoBlock,
    sample_rate: f32,
}

impl<P: Plugin + Default> Rig<P> {
    /// Activate `P` at its defaults, as a host would, with a transport playing at 120 bpm.
    pub fn new(sample_rate: f32, max_block: usize) -> Self {
        let plugin = P::default();
        let params = plugin.params();
        let by_id: Vec<_> = params
            .param_map()
            .into_iter()
            .map(|(id, ptr, _)| (id, ptr))
            .collect();
        for (_, ptr) in &by_id {
            // Safe: `_params` outlives every use of these pointers.
            unsafe { ptr._internal_update_smoother(sample_rate, true) };
        }

        let mut transport = Transport::new(sample_rate);
        transport.playing = true;
        transport.tempo = Some(120.0);
        let mut rig = Self {
            plugin,
            _params: params,
            by_id,
            host: StubHost {
                transport,
                latency: Cell::new(0),
            },
            block: StereoBlock::new(max_block),
            sample_rate,
        };
        rig.activate();
        rig
    }

    /// Activate and reset, as a host does before the first block and after any change of
    /// rate or block size.
    pub(crate) fn activate(&mut self) {
        let config = BufferConfig {
            sample_rate: self.sample_rate,
            min_buffer_size: None,
            max_buffer_size: self.block.left.len() as u32,
            process_mode: ProcessMode::Realtime,
        };
        assert!(
            self.plugin
                .activate(&P::AUDIO_IO_LAYOUTS[0], &config, &mut self.host),
            "{} refused to activate",
            P::NAME
        );
        self.plugin.reset();
    }

    /// Set one parameter by its id, in its own units, with the smoother already arrived.
    ///
    /// An enum takes its variant's index. Panics on an id the plugin does not have, because
    /// a misspelt one would measure the default and say nothing.
    #[allow(clippy::panic, reason = "a rig is for measuring, and no host runs one")]
    pub fn set(&mut self, id: &str, plain: f32) {
        let Some((_, ptr)) = self.by_id.iter().find(|(have, _)| have == id) else {
            panic!("{} has no parameter `{id}`", P::NAME);
        };
        // Safe: `_params` outlives every use of these pointers.
        unsafe {
            ptr._internal_set_normalized_value(ptr.preview_normalized(plain));
            ptr._internal_update_smoother(self.sample_rate, true);
        }
    }

    /// Bring every smoother to its parameter's value, as [`Rig::set`] does for one: for a
    /// test that wrote the parameters some other way, such as a preset load.
    #[cfg(test)]
    pub(crate) fn arrive(&mut self) {
        for (_, ptr) in &self.by_id {
            // Safe: `_params` outlives every use of these pointers.
            unsafe { ptr._internal_update_smoother(self.sample_rate, true) };
        }
    }

    /// Give every parameter a fresh normalised value, with the smoothers left to travel.
    #[cfg(test)]
    pub(crate) fn move_every_parameter(&mut self, mut next: impl FnMut() -> f32) {
        for (_, ptr) in &self.by_id {
            // Safe: `_params` outlives every use of these pointers.
            unsafe {
                ptr._internal_set_normalized_value(next());
                ptr._internal_update_smoother(self.sample_rate, false);
            }
        }
    }

    /// How many samples of latency the plugin has reported, as a host would compensate for.
    ///
    /// Zero until a front end says otherwise, which is the wrapper's own starting figure
    /// and so the one a host sees from a plugin that never calls it.
    #[cfg(test)]
    pub(crate) fn reported_latency(&self) -> u32 {
        self.host.latency.get()
    }

    /// Report this tempo from the next block on. `None` is a host that has none to give.
    #[cfg(test)]
    pub(crate) fn set_tempo(&mut self, bpm: Option<f64>) {
        self.host.transport.tempo = bpm;
    }

    /// The plugin itself, for a test of what a block left behind rather than what it played.
    #[cfg(test)]
    pub(crate) fn plugin(&mut self) -> &mut P {
        &mut self.plugin
    }

    /// Run one block and return what left. Panics if the plugin refuses it, because a
    /// refused block costs nothing and would pass for a fast one.
    #[allow(clippy::panic, reason = "a rig is for measuring, and no host runs one")]
    pub fn process(&mut self, left: &[f32], right: &[f32]) -> (&[f32], &[f32]) {
        if let ProcessStatus::Error(why) = self.run(left, right) {
            panic!("{} refused a block: {why}", P::NAME);
        }
        self.block.samples()
    }

    /// Run one block and return what the plugin told the host.
    fn run(&mut self, left: &[f32], right: &[f32]) -> ProcessStatus {
        let Self {
            plugin,
            host,
            block,
            ..
        } = self;
        block.with(left, right, |buffer| {
            let mut aux = AuxiliaryBuffers {
                inputs: &mut [],
                outputs: &mut [],
            };
            plugin.process(buffer, &mut aux, host)
        })
    }
}

#[cfg(test)]
impl<P: crate::containment::Contained + Default> Rig<P> {
    /// Have the plugin panic inside its next block.
    pub(crate) fn fail_next_block(&mut self) {
        self.plugin.fault().fail_next = true;
    }

    /// Run one block, and say whether the plugin reported an error and left silence.
    pub(crate) fn fails_silent(&mut self, left: &[f32], right: &[f32]) -> bool {
        let refused = matches!(self.run(left, right), ProcessStatus::Error(_));
        let (l, r) = self.block.samples();
        assert!(
            l.iter().chain(r).all(|x| x.is_finite()),
            "{} let a sample that is not finite out",
            P::NAME
        );
        refused && l.iter().chain(r).all(|x| *x == 0.0)
    }

    /// Whether the plugin has panicked since it was last activated.
    pub(crate) fn panicked(&mut self) -> bool {
        self.plugin.fault().tripped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::front::delay::BitShopDelay;

    const BLOCK: usize = 64;

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    #[test]
    fn a_parameter_set_on_the_rig_is_heard_in_the_block() {
        let mut rig = Rig::<BitShopDelay>::new(48_000.0, BLOCK);
        // Dry only, so the block that leaves is the one that arrived at the output gain.
        rig.set("mix", 0.0);
        let input = [0.5; BLOCK];
        let (dry, _) = rig.process(&input, &input);
        assert!((peak(dry) - 0.5).abs() < 1e-3, "dry read {}", peak(dry));

        rig.set("mix", 1.0);
        let (wet, _) = rig.process(&input, &input);
        assert!(peak(wet) < 1e-3, "a 100 % wet delay was heard at once");
    }

    #[test]
    #[should_panic(expected = "has no parameter")]
    fn a_misspelt_parameter_is_refused() {
        Rig::<BitShopDelay>::new(48_000.0, BLOCK).set("mxi", 0.0);
    }
}
