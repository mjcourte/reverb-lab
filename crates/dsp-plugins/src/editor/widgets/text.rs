//! The two text styles the panels use beside the primary one, and the hover text.
//!
//! Separated from the primary by size rather than by colour: egui's `.weak()` is about
//! 45 % of the text colour, which on this ground is grey on grey.

use super::super::metrics::{END_SIZE, SECONDARY_SIZE};

/// Explanatory text at a size and contrast that can actually be read. See SECONDARY_SIZE.
pub(crate) fn secondary(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(SECONDARY_SIZE)
        .color(ui.visuals().text_color())
}

/// Dimmer and smaller than `secondary`, for text that should be readable but never read
/// first: the knob end values, which are a scale rather than a value.
pub(crate) fn tertiary(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(END_SIZE)
        .color(ui.visuals().weak_text_color())
}

/// Attach a parameter's explanation to a whole control row.
///
/// On the row rather than on the label, so hovering the control explains it too, the
/// label is the smaller target and not the one the hand is already heading for.
///
/// Silent when a parameter has no entry. The test that would otherwise belong here lives
/// beside the table in `help`, where it can see every parameter the host knows about
/// rather than only the ones some call site happened to reach.
pub(crate) fn explain(response: egui::Response, name: &str) {
    if let Some(text) = crate::help::help(name) {
        // A greyed-out control is the one a reader most wants explained, and
        // `on_hover_text` says nothing once a widget stops being interactive, so the
        // disabled text is there too. Only where the control is drawn: an `invisible` Ui
        // is disabled as well, and its rect stays in the hit test, so a control nobody
        // can see would otherwise explain itself under the pointer. The Lab's closed tabs
        // are laid out that way, and the disabled text is the one thing they can say.
        let response = response.on_hover_text(text);
        if response.visible() {
            response.on_disabled_hover_text(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::explain;
    use nice_plug::prelude::{FloatParam, FloatRange, Param};

    /// Rest the pointer on one control and report every string the frame drew.
    ///
    /// The control is greyed either way, which is what puts the disabled hover text in
    /// play: `hidden` is the difference between greyed and not drawn at all.
    fn text_under_the_pointer(hidden: bool) -> Vec<String> {
        let param = FloatParam::new("Mix", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 });
        let ctx = egui::Context::default();
        let at = egui::pos2(100.0, 50.0);
        let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(40.0));

        // A tooltip waits for the pointer to settle, and nothing here moves it after the
        // first pass, so the wait is turned off rather than slept through.
        ctx.all_styles_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });

        let mut drawn = Vec::new();
        // The pointer arrives first: a widget is hit-tested from where it was last pass,
        // so the pass that introduces it has no pointer over it yet.
        for pass in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(200.0, 200.0),
                )),
                time: Some(pass as f64 * 0.05),
                events: if pass == 0 {
                    vec![egui::Event::PointerMoved(at)]
                } else {
                    Vec::new()
                },
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let mut builder = egui::UiBuilder::new().max_rect(ui.max_rect());
                if hidden {
                    builder = builder.invisible();
                }
                let mut child = ui.new_child(builder);
                child.disable();
                let response =
                    child.interact(rect, egui::Id::NULL.with("control"), egui::Sense::click());
                explain(response, param.name());
            });
            drawn.clear();
            for clipped in &out.shapes {
                strings(&clipped.shape, &mut drawn);
            }
            out.textures_delta.clear();
        }
        drawn
    }

    /// Every string a shape and its children carry.
    fn strings(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    strings(shape, out);
                }
            }
            _ => {}
        }
    }

    /// A control that is greyed explains itself and one that is not drawn does not.
    ///
    /// The Lab lays every tab out each frame and hides the closed ones, which in egui
    /// disables them too and leaves their rects in the hit test. The disabled hover text
    /// asks only whether the pointer is inside the rect, so a closed tab answered for the
    /// open one: in Late, the pointer over an Early knob's place explained that knob.
    #[test]
    fn a_control_that_is_not_drawn_explains_nothing() {
        let help = crate::help::help("Mix").expect("Mix is explained in the output table");

        let greyed = text_under_the_pointer(false);
        assert!(
            greyed.iter().any(|drawn| drawn == help),
            "a greyed control stopped explaining itself: {greyed:?}"
        );

        let hidden = text_under_the_pointer(true);
        assert!(
            !hidden.iter().any(|drawn| drawn == help),
            "a control nobody can see explained itself: {hidden:?}"
        );
    }
}
