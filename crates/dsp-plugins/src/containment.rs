//! What stands between a front end's block and the host: a panic, or a sample that is not a
//! number, costs sound and nothing else.
//!
//! The host calls in through a C function, and Rust aborts the process when a panic reaches
//! one, so an uncaught panic takes the DAW and the session with it. nice-plug does not catch
//! it. `panic = "unwind"` in the workspace manifest is only what makes catching possible.

use nice_plug::prelude::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

const FAULTED: &str = "the plugin panicked, and is silent until it is activated again";
const NOT_FINITE: &str = "the plugin's output was not finite, so it was silenced and reset";

/// Whether a front end has panicked since it was last activated.
#[derive(Default)]
pub struct Fault {
    pub(crate) tripped: bool,
    /// Panic inside the next block, which is how a test reaches every front end alike.
    #[cfg(test)]
    pub(crate) fail_next: bool,
}

impl Fault {
    /// For `activate`, which is where a front end's state is built afresh.
    pub(crate) fn clear(&mut self) {
        self.tripped = false;
    }
}

/// A front end whose `Plugin::process` is [`contain`].
pub trait Contained: Plugin {
    fn fault(&mut self) -> &mut Fault;

    /// The block itself, which [`contain`] is the only caller of.
    fn play(
        &mut self,
        buffer: &mut Buffer,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus;
}

/// Play a block, and turn a panic into silence that lasts until the next `activate`.
///
/// Silence and not the dry signal, since a panic can leave the buffer half written. It
/// lasts because the state behind it was abandoned mid-block and cannot be trusted.
/// Reported as an error rather than swallowed, so a test that plays a block still fails.
///
/// A feedback path never loses a NaN, so one from the plugin upstream would otherwise stay
/// for good. It is taken out on the way in, where a ringing tail survives it. One that
/// appears anyway, from an overflow, costs that block and the tail.
pub(crate) fn contain<P: Contained>(
    plugin: &mut P,
    buffer: &mut Buffer,
    context: &mut impl ProcessContext<P>,
) -> ProcessStatus {
    if !plugin.fault().tripped {
        // Safe to assert: nothing reads the abandoned state until `activate` clears it.
        let played = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            if std::mem::take(&mut plugin.fault().fail_next) {
                buffer.as_slice()[0].fill(1.0);
                panic!("asked to by a test");
            }
            drop_non_finite(buffer);
            let status = plugin.play(buffer, context);
            if is_finite(buffer) {
                return status;
            }
            // The audio thread may call this: a host does it on a transport jump.
            plugin.reset();
            silence(buffer);
            ProcessStatus::Error(NOT_FINITE)
        }));
        if let Ok(status) = played {
            return status;
        }
        plugin.fault().tripped = true;
    }
    silence(buffer);
    ProcessStatus::Error(FAULTED)
}

fn silence(buffer: &mut Buffer) {
    for channel in buffer.as_slice() {
        channel.fill(0.0);
    }
}

fn drop_non_finite(buffer: &mut Buffer) {
    for x in buffer.as_slice().iter_mut().flat_map(|c| c.iter_mut()) {
        *x = if x.is_finite() { *x } else { 0.0 };
    }
}

/// Reads every sample rather than stopping at the first, which is what lets it vectorise.
fn is_finite(buffer: &mut Buffer) -> bool {
    buffer
        .as_slice()
        .iter()
        .all(|c| c.iter().fold(true, |ok, x| ok & x.is_finite()))
}
