//! How a row of sections and a centred run are arranged.
//!
//! Sizes live in `metrics`, controls in `widgets`; what is here is the two arrangements
//! that every panel was writing out by hand. `README.md`.

use super::chrome::section_sized;

/// Centre content `inner` wide inside a box `outer` wide.
///
/// Both widths are stated. Nothing here asks how much room it has: a layout that centres by
/// filling what it is offered measures four thousand points wide in the headless pass, where
/// nothing bounds it, and the window then opens at that.
pub(crate) fn centred(ui: &mut egui::Ui, outer: f32, inner: f32, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(((outer - inner) * 0.5).max(0.0));
        body(ui);
    });
}

/// A row of sections, every one of them as tall as the tallest.
///
/// Measured rather than counted. A panel's width here is set by the text inside it, a
/// selector wrapping on the width of each variant's name, so no row count can know what a
/// section comes to; `headless::FrontEnd::measured_size` gives up on the same arithmetic for
/// the same reason. The row lays its sections out, takes the tallest, stores it and asks
/// egui for another pass, which is how [`egui::Grid`] resolves its column widths.
///
/// The stored height only ever grows, so the row cannot sit between two heights asking for a
/// pass forever. A section that genuinely gets shorter keeps the taller box until the editor
/// is reopened, which is a box with space in it rather than a row that flickers.
pub(crate) fn section_row(ui: &mut egui::Ui, id: &str, body: impl FnOnce(&mut SectionRow<'_>)) {
    let id = ui.make_persistent_id(id);
    let held: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);

    let tallest = ui
        .horizontal_top(|ui| {
            let mut row = SectionRow {
                ui,
                held,
                tallest: 0.0,
            };
            body(&mut row);
            row.tallest
        })
        .inner;

    if tallest > held {
        ui.ctx().data_mut(|d| d.insert_temp(id, tallest));
        ui.ctx().request_discard("a section row grew");
    }
}

/// The row being built, handed to [`section_row`]'s closure.
pub(crate) struct SectionRow<'a> {
    ui: &'a mut egui::Ui,
    /// The height every section in the row is held to, zero until a pass has measured one.
    held: f32,
    /// The tallest this pass came to, which is what the next pass is held to.
    tallest: f32,
}

impl SectionRow<'_> {
    /// One section of the row, shrink-wrapped across and level with its neighbours down.
    pub(crate) fn section(&mut self, title: &str, body: impl FnOnce(&mut egui::Ui)) {
        let drawn = section_sized(self.ui, title, None, Some(self.held), body);
        self.tallest = self.tallest.max(drawn);
    }

    /// One section that keeps its own height, and sets the row's.
    ///
    /// For a box with one or two knobs in it standing beside a picture. Stretched to a
    /// scope's height it is a tall empty frame, and framed emptiness reads as broken where
    /// the same gap outside the box reads as a small box meaning what it says. A section
    /// holding a comparable amount to its neighbours wants [`section`](Self::section);
    /// reach for this one when the render says the box is mostly air.
    pub(crate) fn compact(&mut self, title: &str, body: impl FnOnce(&mut egui::Ui)) {
        let drawn = section_sized(self.ui, title, None, None, body);
        self.tallest = self.tallest.max(drawn);
    }
}

/// A row of controls that does not wrap, with blank space before the first.
///
/// [`knobs`] wraps at four, which two callers cannot have: the voice grid is five columns
/// wide and every column has to stay under its own heading, and a row centred beneath a
/// scope has no way to say where it should start. `lead` is that blank space, in points.
pub(crate) fn grid_row(ui: &mut egui::Ui, lead: f32, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if lead > 0.0 {
            ui.add_space(lead);
        }
        body(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::metrics::{cell_width, ROW_SPACING};
    use crate::editor::widgets::{KNOBS_PER_ROW, KNOB_WIDTH};
    use crate::headless::frame_with;

    /// One pass of a row holding three sections of deliberately different height.
    fn row_of_three(ui: &mut egui::Ui) {
        section_row(ui, "test", |row| {
            row.section("One", |ui| {
                ui.label("a");
            });
            row.section("Two", |ui| {
                for _ in 0..4 {
                    ui.label("a");
                }
            });
            row.section("Three", |ui| {
                for _ in 0..8 {
                    ui.label("a");
                }
            });
        });
    }

    #[test]
    fn a_row_of_sections_ends_level() {
        crate::editor::clear_panel_widths();
        let (_, out, _) = frame_with((1200.0, 800.0), |ui, _| row_of_three(ui));
        // epaint panics on a dropped delta it believes was never applied, which is a real
        // guard worth not defeating by holding the frame open.
        let mut textures = out.textures_delta;
        textures.clear();

        // The last pass's three, whatever the passes before it came to.
        let drawn = crate::editor::panel_widths();
        let heights: Vec<f32> = drawn.iter().rev().take(3).map(|p| p.height).collect();
        assert_eq!(heights.len(), 3, "three sections should have been recorded");

        let tallest = heights.iter().cloned().fold(0.0f32, f32::max);
        for (name, h) in ["Three", "Two", "One"].iter().zip(&heights) {
            assert!(
                (h - tallest).abs() < 0.5,
                "{name} came to {h} in a row whose tallest is {tallest}"
            );
        }
    }

    #[test]
    fn a_row_of_sections_settles_and_stops_asking() {
        // A fresh context, so the row starts with nothing stored and has to ask once.
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            ..Default::default()
        };

        let pass = |ctx: &egui::Context| {
            let mut out = ctx.run_ui(input(), row_of_three);
            // `run_ui` already spends the discard it is asked for, so what is reported here
            // is whether the *settled* layout wanted another.
            let asked = out.platform_output.request_discard_reasons.len();
            out.textures_delta.clear();
            asked
        };

        pass(&ctx);
        assert_eq!(
            pass(&ctx),
            0,
            "a settled row should not ask for another pass every frame"
        );
    }

    #[test]
    fn a_compact_section_keeps_its_own_height_and_still_sets_the_row_s() {
        crate::editor::clear_panel_widths();
        let (_, out, _) = frame_with((1200.0, 800.0), |ui, _| {
            section_row(ui, "compact", |row| {
                // The tall one is the compact one, so the row's height has to come from a
                // section that is not itself held to it.
                row.compact("Tall", |ui| {
                    for _ in 0..8 {
                        ui.label("a");
                    }
                });
                row.section("Short", |ui| {
                    ui.label("a");
                });
                row.compact("Compact", |ui| {
                    ui.label("a");
                });
            });
        });
        let mut textures = out.textures_delta;
        textures.clear();

        let drawn = crate::editor::panel_widths();
        let by = |name: &str| {
            drawn
                .iter()
                .rev()
                .find(|p| p.title == name)
                .unwrap_or_else(|| panic!("no {name} panel was laid out"))
                .height
        };
        assert!(
            (by("Short") - by("Tall")).abs() < 0.5,
            "a stretched section should have reached the compact one's {}, not {}",
            by("Tall"),
            by("Short")
        );
        assert!(
            by("Compact") < by("Tall") - 1.0,
            "a compact section should have kept its own height, not grown to {}",
            by("Tall")
        );
    }

    #[test]
    fn a_cell_width_counts_the_gaps_between_the_cells() {
        assert_eq!(
            cell_width(KNOBS_PER_ROW),
            KNOBS_PER_ROW as f32 * KNOB_WIDTH + (KNOBS_PER_ROW as f32 - 1.0) * ROW_SPACING
        );
        // One cell has no gap to a neighbour, and two have exactly one between them.
        assert_eq!(cell_width(1), KNOB_WIDTH);
        assert_eq!(cell_width(2), 2.0 * KNOB_WIDTH + ROW_SPACING);
    }

    #[test]
    fn centring_never_asks_how_much_room_it_has() {
        // No screen rect at all, so `available_width` is egui's own unbounded default and a
        // layout that reached for it would report thousands of points.
        let (_, out, size) = frame_with((f32::INFINITY, f32::INFINITY), |ui, _| {
            centred(ui, cell_width(4), KNOB_WIDTH, |ui| {
                ui.add_space(KNOB_WIDTH);
            });
        });
        let mut textures = out.textures_delta;
        textures.clear();
        assert!(
            size.x < cell_width(4) + 1.0,
            "centring came to {} points wide against a stated {}",
            size.x,
            cell_width(4)
        );
    }
}
