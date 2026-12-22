//! The host stand-in a frame reports its gestures to.
//!
//! Every control needs a `ParamSetter` to report its gesture, and a setter comes from a
//! `GuiContext`, which the framework builds from the host. `GuiContext::new` is public and
//! `GuiContextInner` is an ordinary trait, so this stands in for the host and counts the
//! gestures instead of forwarding them.

use nice_plug::context::gui::GuiContextInner;
use nice_plug::context::PluginApi;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// A `GuiContext` with no host behind it.
///
/// Parameter gestures are counted rather than applied. Counting is not decoration: a
/// control that never calls `begin_set_parameter` is invisible to host automation, which
/// is a real bug this project has already had, and the count is how a test can see that
/// the gesture calls exist at all without a host to receive them.
#[derive(Default)]
pub struct OfflineGui {
    pub begins: AtomicUsize,
    pub sets: AtomicUsize,
    pub ends: AtomicUsize,
    /// The normalized value last set, as `f32` bits, so a test can see where a gesture went.
    pub last: AtomicU32,
}

impl GuiContextInner for OfflineGui {
    fn plugin_api(&self) -> PluginApi {
        // Standalone is the honest answer: there is no host of any kind here.
        PluginApi::Standalone
    }

    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {
        self.begins.fetch_add(1, Ordering::Relaxed);
    }

    unsafe fn raw_set_parameter_normalized(&self, _param: ParamPtr, normalized: f32) {
        self.sets.fetch_add(1, Ordering::Relaxed);
        self.last.store(normalized.to_bits(), Ordering::Relaxed);
    }

    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {
        self.ends.fetch_add(1, Ordering::Relaxed);
    }

    fn get_state(&self) -> PluginState {
        PluginState {
            version: env!("CARGO_PKG_VERSION").to_string(),
            params: Default::default(),
            fields: Default::default(),
        }
    }

    fn set_state(&self, _state: PluginState) {}

    fn request_restart(&self) {}
}
