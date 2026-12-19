//! The window a front end opens, the ground it is painted on, and the box a run of rows
//! sits in.
//!
//! Everything a panel *sits in* and nothing a panel *draws*, which is the line that lets
//! the Lab and the twelve front ends share it. The controls themselves are `widgets/`.

use nice_plug_egui::resizable_window::ResizableWindow;

use super::metrics::*;
use super::theme::{self, GROUND, PANEL_FILL, PANEL_SHADOW};

/// What the corner of every window says.
///
/// The plugins are GPL-3.0, which entitles whoever holds a binary to its source, and the
/// repository is where that source is. `Plugin::URL` hands a host the same address, but
/// only a host that chooses to show it, and this is the copy a player sees whatever their
/// host does. One string, drawn by [`chrome`], so it cannot be on twelve panels and
/// missing from the thirteenth.
const WATERMARK: &str = "\u{a9} 2026 Matt Courtemanche \u{b7} github.com/mjcourte/reverb-lab";

/// A titled group of rows, on a panel of its own.
///
/// The panel is not decoration: the ground has a lot of local contrast and a label drawn
/// straight onto it loses wherever it crosses a bright patch. Translucent rather than
/// opaque, so at `PANEL_ALPHA` the ground still reads through and a panel is a recess in it
/// rather than a rectangle laid on top; a shadow separates the two. `README.md` is the
/// record.
///
/// `width` is the panel's inner width, or `None` to shrink-wrap its contents. Every section
/// in a column passes `PANEL_WIDTH`, which is what keeps a column's edges straight. The
/// band across the top passes `None`, its panels sitting side by side, so a stated width
/// there would be hand-added from five knobs, two gaps and a monitor pair.
pub(crate) fn section(
    ui: &mut egui::Ui,
    title: &str,
    width: Option<f32>,
    body: impl FnOnce(&mut egui::Ui),
) {
    section_sized(ui, title, width, None, body);
}

/// A section held to a height as well as a width, and reporting the height it came to.
///
/// The height is the inner height, inside the panel's own frame, which is what makes the
/// figure a fixed point: `layout::section_row` feeds a measured height back in, and feeding
/// back the outer height instead would grow the panel by its frame on every pass.
///
/// Only [`section`] and the row call this, which is why it takes four arguments rather than
/// becoming the whole crate's spelling of a box.
pub(super) fn section_sized(
    ui: &mut egui::Ui,
    title: &str,
    width: Option<f32>,
    height: Option<f32>,
    body: impl FnOnce(&mut egui::Ui),
) -> f32 {
    let drawn = panel().show(ui, |ui| {
        // Top-down explicitly: a frame's contents inherit the layout around it, so without
        // this a section placed in a `horizontal_top` row puts its heading to the left of
        // its contents and lays every row out side by side.
        ui.vertical(|ui| {
            // Both bounds, so a short section's panel is as wide as a tall one's rather
            // than shrinking to its widest row.
            if let Some(width) = width {
                ui.set_min_width(width);
                ui.set_max_width(width);
            }
            // The minimum only: a section given a row's height still grows past it if its
            // own contents need more, and that growth is what the next pass is told about.
            if let Some(height) = height {
                ui.set_min_height(height);
            }

            ui.label(egui::RichText::new(title).strong());
            ui.add_space(2.0);
            body(ui);
            ui.min_rect().height()
        })
        .inner
    });
    record_panel(title, width, drawn.response.rect.width(), drawn.inner);
    ui.add_space(PANEL_GAP);
    drawn.inner
}

/// Remember how wide a section's panel came out, for the test that checks they match.
/// Compiled out entirely when not testing.
#[cfg(test)]
fn record_panel(title: &str, asked: Option<f32>, got: f32, tall: f32) {
    PANELS.with(|w| {
        w.borrow_mut().push(Panel {
            title: title.to_string(),
            asked,
            width: got,
            height: tall,
        })
    });
}

#[cfg(not(test))]
fn record_panel(_title: &str, _asked: Option<f32>, _got: f32, _tall: f32) {}

/// One section's panel, as it was laid out.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct Panel {
    pub title: String,
    /// The width it was held to, or `None` where it shrink-wrapped its contents.
    pub asked: Option<f32>,
    pub width: f32,
    /// The inner height, inside the frame, which is what a row holds its sections to.
    pub height: f32,
}

#[cfg(test)]
thread_local! {
    static PANELS: std::cell::RefCell<Vec<Panel>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Forget what the last layout recorded, so a test measures its own.
#[cfg(test)]
pub(crate) fn clear_panel_widths() {
    PANELS.with(|w| w.borrow_mut().clear());
}

/// How wide each section's panel came out, in the order they were laid out.
///
/// A test cannot ask egui what a past frame laid out, and reading panel edges back out of
/// the rendered picture breaks the first time the finish changes. Measured rather than
/// modelled, which is the rule every window size here follows.
#[cfg(test)]
pub(crate) fn panel_widths() -> Vec<Panel> {
    PANELS.with(|w| w.borrow().clone())
}

/// The frame every section sits in. Its colours are `theme.rs`.
pub(super) fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL_FILL)
        .inner_margin(PANEL_MARGIN)
        .corner_radius(PANEL_RADIUS)
        .stroke(egui::Stroke::new(PANEL_STROKE, theme::panel_hairline()))
        .shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: PANEL_SHADOW,
        })
}

/// A column one panel wide.
///
/// The layout scan in `metrics.rs` counts one `column(` per column, so a column drawn
/// conditionally wants the condition inside the body rather than around the call.
pub(super) fn column(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        // Both bounds: the maximum stops a wrapped paragraph pushing a column wider than
        // its share and clipping a neighbour.
        ui.set_min_width(COLUMN_WIDTH);
        ui.set_max_width(COLUMN_WIDTH);
        body(ui);
    });
}

thread_local! {
    /// Set while a panel is being laid out only so that it can be measured.
    ///
    /// A front end's window size is computed by laying its panel out, and the parameters a
    /// layout needs carry the window size with them, so without this a measurement would
    /// ask for the number it is producing. The editor state does not affect layout, so any
    /// size will do while this is set, and the ground is skipped because generating a noise
    /// field costs real time and cannot move a control.
    static MEASURING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the frame being laid out is a measurement rather than a picture.
pub(crate) fn measuring() -> bool {
    MEASURING.with(|m| m.get())
}

/// Lay something out as a measurement. Not re-entrant, and does not need to be.
///
/// The flag is cleared by a guard rather than after the call: a panic in the layout would
/// otherwise leave it set for the life of the thread, and every panel drawn afterwards
/// would report its minimum size instead of the size it wants, which is a working layout at
/// the wrong dimensions and indistinguishable downstream from the real thing.
pub(crate) fn while_measuring<R>(f: impl FnOnce() -> R) -> R {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            MEASURING.with(|m| m.set(false));
        }
    }

    MEASURING.with(|m| m.set(true));
    let _clear = Clear;
    f()
}

/// The window, the ground it is painted on, and the inset inside it.
///
/// Everything a panel *sits in* and nothing a panel *draws*, which is the line that lets
/// the Lab and the twelve front ends share it.
///
/// Returns what the contents came to, inset included, which is what a window has to cover.
/// Measured rather than modelled, for the reason [`layout`]'s own measurement gives.
pub(crate) fn chrome(
    ui: &mut egui::Ui,
    id: &str,
    min_size: egui::Vec2,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Vec2 {
    let content = std::cell::Cell::new(egui::Vec2::ZERO);

    ResizableWindow::new(id).min_size(min_size).show(ui, |ui| {
        // Inside the window rather than before it, because `ResizableWindow` is a
        // `CentralPanel` and a central panel fills its rect with `panel_fill` before the
        // closure runs. Painted before any widget, so everything lands on top.
        //
        // Whatever the host asked for, the editor's own palette wins. See `theme.rs`.
        *ui.visuals_mut() = theme::visuals();
        ui.painter()
            .rect_filled(ui.ctx().content_rect(), 0.0, GROUND);

        // NONE rather than default: it paints no fill or stroke, so this is an inset and
        // nothing else.
        let inner = egui::Frame::NONE
            .inner_margin(WINDOW_MARGIN)
            .show(ui, |ui| {
                contents(ui);
                ui.min_rect().size()
            });
        content.set(inner.inner + egui::Vec2::splat(2.0 * WINDOW_MARGIN as f32));

        watermark(ui);
    });

    release_the_keyboard(ui.ctx());

    content.get()
}

/// Paint [`WATERMARK`] into the bottom-left corner of the window.
///
/// **Painted and not laid out.** What [`chrome`] returns is what sizes every window, and a
/// widget added inside the measured frame would grow all thirteen of them by a line. This
/// writes straight to the painter against the window's own rect, so it costs the layout
/// nothing and lands in the inset the panels already leave clear.
///
/// The **left** of the two bottom corners. `ResizableWindow` paints its drag grip into the
/// right one after this closure returns, so a mark there is hatched over at its last few
/// characters. Nothing reaches the left corner: the margin is `WINDOW_MARGIN` on every side
/// and the mark is smaller than that.
fn watermark(ui: &egui::Ui) {
    let rect = ui.ctx().content_rect();
    ui.painter().text(
        rect.left_bottom() + egui::vec2(WATERMARK_INSET, -WATERMARK_INSET),
        egui::Align2::LEFT_BOTTOM,
        WATERMARK,
        egui::FontId::proportional(WATERMARK_SIZE),
        theme::watermark(),
    );
}

/// Hand the keyboard back to the host unless a value is actually being typed.
///
/// `egui-baseview` asks `egui_wants_keyboard_input()` whether the editor handled a key and
/// reports it to the backend as an `EventStatus`. egui answers yes whenever **any** widget
/// holds focus, and a clicked button or knob keeps focus after the click, so one click
/// anywhere takes the spacebar from the transport until the editor closes.
///
/// **This works only where the backend reads that status, which on baseview 0.4.2 means
/// macOS and not Windows**, whose backend blanks the message after discarding what the
/// window procedure returns. Kept because it is correct and costs nothing.
/// `DEAD-ENDS.md` has the trace.
///
/// The only widget here with a real claim on the keyboard is the knob's value field while
/// it is being typed into, which `TextEdit::load_state` recognises without the panels
/// having to report it: a focused id with text-edit state behind it is a text field, and
/// anything else is a control that happens to have been clicked.
///
/// Called from [`chrome`] so it covers every panel, including any added later.
fn release_the_keyboard(ctx: &egui::Context) {
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return;
    };
    if egui::TextEdit::load_state(ctx, focused).is_some() {
        return;
    }
    ctx.memory_mut(|m| m.surrender_focus(focused));
}

/// A front end's name, on a panel, with room beside it.
///
/// On a panel because the ground is a noise field, against which bare title text is the
/// least readable in the editor. `body` draws *inside* this panel for the same reason,
/// which is the arrangement the Lab's heading and preset picker have always had.
pub(crate) fn title(ui: &mut egui::Ui, text: &str, body: impl FnOnce(&mut egui::Ui)) {
    panel().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading(text);
            ui.add_space(TITLE_GAP);
            body(ui);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::{chrome, measuring, while_measuring};

    /// Measurement mode has to end with the layout that asked for it, panic included.
    ///
    /// A flag left set outlives the frame that set it: every panel laid out on that thread
    /// afterwards reports its minimum size, which is a window that works and is wrong.
    #[test]
    fn a_panic_while_measuring_does_not_leave_the_flag_set() {
        assert!(!measuring(), "the flag was set before the test began");

        let escaped = std::panic::catch_unwind(|| while_measuring(|| panic!("layout gave up")));

        assert!(escaped.is_err(), "the panic did not leave while_measuring");
        assert!(!measuring(), "the flag outlived the panic");
    }

    /// Runs one frame of `chrome` and reports what still holds focus after it.
    fn focus_after_chrome(mut body: impl FnMut(&mut egui::Ui)) -> Option<egui::Id> {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                ..Default::default()
            },
            |ui| {
                chrome(ui, "focus-test", egui::Vec2::new(200.0, 150.0), &mut body);
            },
        );
        // The font atlas arrives as a texture delta and epaint panics on drop if one
        // goes unapplied. Nothing here rasterises, so it is dropped on purpose.
        out.textures_delta.clear();
        ctx.memory(|m| m.focused())
    }

    /// A clicked control gives the keyboard back, so the host still gets the spacebar.
    ///
    /// The editor keeps a key only when `egui_wants_keyboard_input` says so, and egui
    /// answers that from whether *any* widget holds focus. A clicked button or knob keeps
    /// focus in egui, so before this one click anywhere took the transport's spacebar
    /// until the window closed, reported from Reaper, where other plugins pass it on.
    #[test]
    fn a_clicked_control_hands_the_keyboard_back_to_the_host() {
        let left = focus_after_chrome(|ui| {
            let b = ui.button("a control");
            b.request_focus();
        });
        assert_eq!(
            left, None,
            "a control kept the keyboard, so the host never sees the spacebar"
        );
    }

    /// A value being typed keeps the keyboard, because it is genuinely using it.
    ///
    /// The other half of the claim, and the one that stops the fix from being "never
    /// accept a key": the knob's value field has to go on receiving digits. Without this
    /// a release that surrendered focus unconditionally would pass both tests above and
    /// still break typing.
    #[test]
    fn a_value_being_typed_keeps_the_keyboard() {
        let mut text = String::from("12");
        let left = focus_after_chrome(|ui| {
            let e = ui.add(egui::TextEdit::singleline(&mut text));
            e.request_focus();
        });
        assert!(
            left.is_some(),
            "the value field lost the keyboard, so a typed value cannot be entered"
        );
    }

    /// Modifiers do not depend on any of this.
    ///
    /// Recorded because it is the question the fix invites: if the editor stops keeping
    /// keys, does shift-drag still work? It does, and not by luck:
    /// `egui-baseview` calls `update_modifiers` at the top of its keyboard arm, before it
    /// decides whether the key was captured, so modifier state is tracked either way.
    /// A test cannot reach that code from here, so this one pins the part that is ours.
    /// It is not idle: egui clears every modifier on `WindowFocused(false)`, so a release
    /// that went about losing focus the wrong way would drop shift mid-drag.
    #[test]
    fn handing_the_keyboard_back_does_not_disturb_the_modifiers() {
        let ctx = egui::Context::default();
        let seen = std::cell::Cell::new(egui::Modifiers::NONE);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                // `ModifiersChanged`, not `Key`: egui takes its modifier state from the
                // former only, which is worth knowing before writing a test that sets
                // modifiers on a key event and watches it read back as none.
                events: vec![egui::Event::ModifiersChanged(egui::Modifiers::SHIFT)],
                ..Default::default()
            },
            |ui| {
                chrome(ui, "mod-test", egui::Vec2::new(200.0, 150.0), |ui| {
                    ui.button("a control").request_focus();
                });
                seen.set(ui.input(|i| i.modifiers));
            },
        );
        out.textures_delta.clear();
        assert!(seen.get().shift, "shift was lost with the focus");
    }
}
