//! How a row of sections, a centred run and a grid of controls are arranged.
//!
//! Sizes live in `metrics`, controls in `widgets`; what is here is the arrangements that
//! every panel was writing out by hand. `README.md`.

use super::chrome::section_sized;
use super::metrics::{GRID_HEADING_HEIGHT, GRID_LABEL_WIDTH, ROW_HEIGHT};
use super::theme::{tinted, Tint};
use super::widgets::{secondary, tertiary, END_HEIGHT, KNOB_DIAMETER, KNOB_WIDTH};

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

/// One end of a grid's axis: what the row or column is called, and what it carries.
///
/// A tint belongs to the axis rather than to a cell, which is what makes a grid safe to
/// turn over: the voices move from the top edge to the left edge with nothing at the call
/// site saying so.
pub(crate) struct Edge<'a> {
    label: &'a str,
    tint: Option<Tint>,
    /// The scale every cell on this axis shares, where the edge carries it rather than
    /// each cell drawing its own.
    ends: Option<(&'a str, &'a str)>,
}

impl<'a> Edge<'a> {
    pub(crate) fn new(label: &'a str) -> Self {
        Edge {
            label,
            tint: None,
            ends: None,
        }
    }

    /// The voice this row or column belongs to, which lights every cell on it.
    pub(crate) fn voice(self, tint: Tint) -> Self {
        Edge {
            tint: Some(tint),
            ..self
        }
    }

    /// The scale for the whole axis, in place of one under every cell.
    pub(crate) fn ends(self, lo: &'a str, hi: &'a str) -> Self {
        Edge {
            ends: Some((lo, hi)),
            ..self
        }
    }
}

/// A grid of controls that names each axis once, on its own edge.
///
/// What the tap and voice grids do by hand repeats a row's name in every cell across it,
/// `Level` four times over, and says a column's identity nowhere but in one row of labels
/// that has to stand in for all of them. Naming each axis on its edge frees the name row
/// inside every cell, which is what the saving actually is.
///
/// A cell is lit by whichever axis carries a voice, so the closure that draws it says
/// nothing about colour and the association survives being turned over. A closure that
/// draws nothing leaves a hole of one cell rather than closing the row up.
///
/// `transposed` turns the picture over. The cell closure is **always called with
/// `(down, across)` in the caller's own terms**, whatever the picture does, so turning a
/// grid over cannot quietly read a parameter off by an axis. That is the whole of what
/// makes it safe to experiment with: an orientation is one word at the call site.
pub(crate) struct Grid<'a> {
    pub(crate) down: &'a [Edge<'a>],
    pub(crate) across: &'a [Edge<'a>],
    pub(crate) transposed: bool,
}

/// Draw a [`Grid`], one cell at a time.
pub(crate) fn knob_grid(
    ui: &mut egui::Ui,
    grid: &Grid<'_>,
    mut cell: impl FnMut(&mut egui::Ui, usize, usize),
) {
    // Which axis is drawn which way round is the only thing `transposed` changes. The
    // indices handed out below are untouched by it.
    let (headings, labels) = if grid.transposed {
        (grid.down, grid.across)
    } else {
        (grid.across, grid.down)
    };

    ui.vertical(|ui| {
        grid_row(ui, 0.0, |ui| {
            ui.add_space(GRID_LABEL_WIDTH);
            for head in headings {
                heading(ui, head);
            }
        });
        for (l, label) in labels.iter().enumerate() {
            grid_row(ui, 0.0, |ui| {
                edge_label(ui, label);
                for h in 0..headings.len() {
                    let (down, across) = if grid.transposed { (h, l) } else { (l, h) };
                    let from = ui.cursor().left();
                    // The axis that carries a voice lights the cell, whichever way round
                    // the grid is drawn, so a call site states a tint once and on the
                    // thing it actually belongs to.
                    match grid.across[across].tint.or(grid.down[down].tint) {
                        Some(tint) => tinted(ui, tint, |ui| cell(ui, down, across)),
                        None => cell(ui, down, across),
                    }
                    // A cell that draws nothing still holds its place, so a hole in a
                    // ragged grid keeps the cells after it under their own headings. The
                    // Modulation panel's voice rows are two of four, which is the case.
                    let drawn = ui.cursor().left() - from;
                    if drawn < KNOB_WIDTH {
                        ui.add_space(KNOB_WIDTH - drawn);
                    }
                }
            });
        }
    });
}

/// One column's name, over the cells it belongs to.
fn heading(ui: &mut egui::Ui, edge: &Edge<'_>) {
    let text = secondary(ui, edge.label);
    let text = match edge.tint {
        Some(tint) => text.color(tint.lead()),
        None => text,
    };
    ui.add_sized(
        [KNOB_WIDTH, GRID_HEADING_HEIGHT],
        egui::Label::new(text).truncate(),
    );
}

/// One row's name in the gutter, with the scale its cells share where it carries one.
///
/// Sized to the dial rather than to the whole cell, so the name sits level with the row of
/// arcs it reads across rather than with the text under them.
fn edge_label(ui: &mut egui::Ui, edge: &Edge<'_>) {
    let block = egui::vec2(GRID_LABEL_WIDTH, KNOB_DIAMETER);
    let centred = egui::Layout::top_down(egui::Align::Center);
    ui.allocate_ui_with_layout(block, centred, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let text = secondary(ui, edge.label);
        let text = match edge.tint {
            Some(tint) => text.color(tint.lead()),
            None => text,
        };
        // Centred in the dial's own height, by hand: a layout that centres its contents
        // cannot say how tall they are until they are in, which is the same trap
        // `widgets/knob.rs` records about `add_enabled_ui`.
        let ends = if edge.ends.is_some() { 2.0 } else { 0.0 };
        let lines = ROW_HEIGHT + ends * END_HEIGHT;
        ui.add_space(((KNOB_DIAMETER - lines) * 0.5).max(0.0));
        ui.add_sized(
            [GRID_LABEL_WIDTH, ROW_HEIGHT],
            egui::Label::new(text).truncate(),
        );
        // One end to a line. A gutter wide enough to hold "-1.000x - +3.000x" across is a
        // gutter as wide as the cell it saves, and the scales that need the room are
        // exactly the ones a row carries because its cells all share them.
        if let Some((lo, hi)) = edge.ends {
            for end in [lo, hi] {
                ui.add_sized(
                    [GRID_LABEL_WIDTH, END_HEIGHT],
                    egui::Label::new(tertiary(ui, end)).truncate(),
                );
            }
        }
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

    /// One grid drawn both ways round, as the pairs its closure was handed and the
    /// extent it came to.
    fn grid_pairs(transposed: bool) -> (Vec<(usize, usize)>, egui::Vec2) {
        let down: Vec<Edge<'_>> = ["Level", "Pan", "Send"]
            .iter()
            .map(|n| Edge::new(n))
            .collect();
        let across: Vec<Edge<'_>> = (0..4)
            .map(|i| Edge::new(["T1", "T2", "T3", "T4"][i]).voice(Tint::voice(i)))
            .collect();
        let mut pairs = Vec::new();
        let (_, out, size) = crate::headless::frame_with((800.0, 800.0), |ui, _| {
            pairs.clear();
            let grid = Grid {
                down: &down,
                across: &across,
                transposed,
            };
            knob_grid(ui, &grid, |ui, d, a| {
                pairs.push((d, a));
                ui.allocate_space(egui::vec2(KNOB_WIDTH, 40.0));
            });
        });
        let mut textures = out.textures_delta;
        textures.clear();
        (pairs, size)
    }

    /// Turning a grid over draws the same cells, numbered the same way.
    ///
    /// The whole of what makes an orientation safe to change: the closure is handed
    /// `(down, across)` in the caller's own terms whatever the picture does, so a grid
    /// turned over cannot quietly read a parameter off by an axis. Only the picture moves,
    /// which is what the extent is here to say.
    #[test]
    fn turning_a_grid_over_draws_the_same_cells() {
        let (upright, wide) = grid_pairs(false);
        let (turned, tall) = grid_pairs(true);

        assert_eq!(upright.len(), 12, "three rows of four is twelve cells");
        let mut a = upright.clone();
        let mut b = turned.clone();
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b, "the two orientations were handed different cells");
        // Every pair once, so a cell cannot be drawn twice while another is missed.
        a.dedup();
        assert_eq!(a.len(), 12, "a cell was drawn more than once");
        // And the two are not the same picture: four columns across becomes three.
        assert!(
            (wide.x - tall.x - KNOB_WIDTH).abs() < 1.0,
            "four columns came to {} and three to {}, a column being {KNOB_WIDTH}",
            wide.x,
            tall.x
        );
    }

    /// A cell that draws nothing still holds its place.
    ///
    /// What a ragged grid needs: the Modulation panel's last two voice rows start a column
    /// in, and a row that closed up would put every cell after the hole under the wrong
    /// heading. Measured as where each cell begins, not as what the grid came to: the
    /// heading row draws every column whatever the rows below it do, so the grid's own
    /// width says nothing about this.
    #[test]
    fn a_grid_cell_that_draws_nothing_still_holds_its_place() {
        let starts = |hole: bool| {
            let down = [Edge::new("Level"), Edge::new("Pan")];
            let across = [Edge::new("T1"), Edge::new("T2"), Edge::new("T3")];
            let mut left = Vec::new();
            let (_, out, _) = crate::headless::frame_with((800.0, 800.0), |ui, _| {
                left.clear();
                let grid = Grid {
                    down: &down,
                    across: &across,
                    transposed: false,
                };
                knob_grid(ui, &grid, |ui, d, a| {
                    left.push(ui.cursor().left());
                    if hole && (d, a) == (0, 0) {
                        return;
                    }
                    ui.allocate_space(egui::vec2(KNOB_WIDTH, 40.0));
                });
            });
            let mut textures = out.textures_delta;
            textures.clear();
            left
        };
        let full = starts(false);
        let holed = starts(true);
        assert_eq!(full.len(), 6, "two rows of three is six cells");
        for (i, (f, h)) in full.iter().zip(&holed).enumerate() {
            assert!(
                (f - h).abs() < 0.5,
                "cell {i} began at {h} with a hole in the row and at {f} without one"
            );
        }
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
