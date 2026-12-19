//! Waking the editor for the things that move without anybody touching them.
//!
//! egui redraws on input, so a meter needs a frame asked for on its behalf. The obvious
//! way to ask, `Context::request_repaint_after`, goes to baseview's waker, and on macOS
//! that sets a flag on the view for its next frame, which an embedded plugin view is not
//! reliably given while it sits unfocused under a still cursor. The symptom is a meter
//! that moves only while the mouse does.
//!
//! The adapter's own `RepaintNotifier` is the path that does not depend on that: a flag
//! the editor polls on a timer of its own, which is why `create_egui_editor` takes one.
//! It belongs to the editor, and the widget that needs it has only a `Ui`, so the editor
//! leaves a clone in egui's memory on the way past.

use nice_plug_egui::RepaintNotifier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// The editor's notifier, in egui's memory under a key of its own.
///
/// `asks` counts what went to it. The adapter keeps the notifier's own flag private and
/// consumes it on the editor's timer, so without this a test could see that a notifier
/// was *reachable* and never that a widget reached it, which is the half that broke.
#[derive(Clone)]
struct Waker {
    notifier: RepaintNotifier,
    asks: Arc<AtomicUsize>,
}

/// Where the clone sits. One editor to one context, so one key is enough.
fn slot() -> egui::Id {
    egui::Id::NULL.with("bitshop-repaint")
}

/// Leave the notifier where the widgets can find it. Called as the editor is built.
pub(crate) fn hold(ctx: &egui::Context, notifier: RepaintNotifier) {
    let waker = Waker {
        notifier,
        asks: Arc::new(AtomicUsize::new(0)),
    };
    ctx.data_mut(|d| d.insert_temp(slot(), waker));
}

/// Ask for another frame, for a reading that changes on its own.
///
/// The rate is the editor's poll interval rather than anything asked for here, so a
/// caller cannot set its own and two callers cannot disagree. Nothing happens when no
/// notifier was left, which is the case under `headless`, where frames are drawn to
/// order and a request for one more would never be answered.
pub(crate) fn ask(ctx: &egui::Context) {
    if let Some(waker) = ctx.data(|d| d.get_temp::<Waker>(slot())) {
        waker.asks.fetch_add(1, Ordering::Relaxed);
        waker.notifier.request_repaint();
    }
}

/// How many times a frame was asked for since the notifier was left here.
#[cfg(test)]
fn asks(ctx: &egui::Context) -> usize {
    ctx.data(|d| d.get_temp::<Waker>(slot()))
        .map_or(0, |w| w.asks.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{knob, meter, MeterOrigin};
    use crate::headless::frame_with;
    use nice_plug::prelude::{FloatParam, FloatRange};

    /// Asking before the editor has left a notifier is a no-op, not a panic. Headless
    /// draws every frame to order and never leaves one.
    #[test]
    fn asking_with_no_notifier_left_does_nothing() {
        let ctx = egui::Context::default();
        assert_eq!(asks(&ctx), 0);
        ask(&ctx);
        assert_eq!(asks(&ctx), 0, "a bare context counted an ask");
    }

    /// A widget that moves on its own asks; one that does not, does not.
    ///
    /// The real claim of the module, and two-sided because the positive alone would
    /// pass against a `meter` that never asked, if anything else in the frame did.
    #[test]
    fn only_the_widgets_that_move_ask_for_another_frame() {
        let dial = FloatParam::new("Dial", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 });
        for (name, moving) in [("meter", true), ("knob", false)] {
            let mut counted = 0;
            let (_ctx, mut out, _) = frame_with((200.0, 200.0), |ui, setter| {
                hold(ui.ctx(), RepaintNotifier::new());
                if moving {
                    meter(ui, "Level", -12.0, (-60.0, 0.0), MeterOrigin::Bottom);
                } else {
                    knob(ui, "Dial", &dial, setter);
                }
                counted = asks(ui.ctx());
            });
            // The frame's textures have to be taken, or epaint panics as they drop.
            out.textures_delta.clear();
            assert_eq!(counted > 0, moving, "a {name} asked {counted} times");
        }
    }
}
