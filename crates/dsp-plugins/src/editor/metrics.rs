//! Every size the editor lays out against.
//!
//! Labels are added with `add_sized` at a fixed `LABEL_WIDTH` and every column is the same
//! computed `COLUMN_WIDTH`. `set_min_width` on an inner column cannot widen the window, so
//! a width picked by eye clips its contents rather than growing the frame.

use super::widgets::{KNOB_CELL_HEIGHT, KNOB_WIDTH};

/// How wide and tall the tail-modulation picture is drawn.
pub(crate) const SCOPE_WIDTH: f32 = 300.0;
pub(crate) const SCOPE_HEIGHT: f32 = 128.0;
/// The picture is a box with a border; the knobs below want to be clear of it.
pub(crate) const SCOPE_KNOB_GAP: f32 = 10.0;

/// Widest label is "Bass Crossover"; this leaves room for it without wrapping.
pub(super) const LABEL_WIDTH: f32 = 116.0;
pub(super) const SLIDER_WIDTH: f32 = 150.0;

/// How wide a captioned button group may grow before it wraps.
///
/// The slider width a selector stands in place of. Narrower stacks the Lab's
/// "Scatter (continuous)" into three lines.
pub(crate) const CHOICE_WIDTH: f32 = SLIDER_WIDTH;
/// Between two pills in a set, across and down.
///
/// Tighter than `ROW_SPACING`: a set is one control and its options should read as a block,
/// where the gap between two controls says they are separate things.
pub(crate) const PILL_GAP: egui::Vec2 = egui::Vec2::new(4.0, 3.0);

/// The switch pill. Narrow, because its whole job is to not look like a slider.
pub(super) const TOGGLE_WIDTH: f32 = 36.0;
/// Explanatory text: the notes, the subtitle, the map axis labels.
///
/// Full text colour, separated by size alone. egui's `.weak()` is about 45 % of the text
/// colour, which on this ground is grey on grey, and `.small()` is about 9 pt: both suit a
/// desktop app read up close rather than a plugin window across a desk.
pub(super) const SECONDARY_SIZE: f32 = 11.5;
/// Inset between the window frame and anything drawn in it.
///
/// `i8` because that is what `egui::Margin` takes.
pub(super) const WINDOW_MARGIN: i8 = 10;
pub(super) const ROW_HEIGHT: f32 = 20.0;
pub(crate) const ROW_SPACING: f32 = 6.0;

/// How wide `n` knob cells come to, the gaps between them included.
///
/// One function because the arithmetic had four spellings, and they disagreed: the Delay's
/// scope wrote `7.0 * KNOB_WIDTH` and so drew six gaps short of the knob rows it sits over.
pub(crate) const fn cell_width(n: usize) -> f32 {
    n as f32 * KNOB_WIDTH + (n as f32 - 1.0) * ROW_SPACING
}

/// A size in knob cells: `w` across, `h` rows down.
///
/// What a picture beside a run of knobs is stated in, so the two end level by construction
/// rather than by a constant picked to look as though they do.
pub(crate) const fn cells(w: usize, h: usize) -> egui::Vec2 {
    egui::Vec2::new(cell_width(w), h as f32 * KNOB_CELL_HEIGHT)
}

/// How wide a preset menu is drawn, so the longest name does not set the header's width.
///
/// Four dials wide rather than four cells: it stands where a row of knobs would stand, and
/// whether it should carry their gaps too is a question for a render, not for arithmetic.
pub(crate) const PRESET_MENU_WIDTH: f32 = 4.0 * KNOB_WIDTH;

/// The same menu on a panel too narrow to give it four dials.
///
/// Four dials plus the heading, the user bank and the input picker come to more than a
/// three-section panel is wide, and a header wider than the sections under it puts the
/// window's width in the title row and leaves the air beside the sections. Which width a
/// front end wants is a judgement a render settles, as `compact` is for a section:
/// `README.md` has that case and this is the same one a row higher.
pub(crate) const PRESET_MENU_NARROW: f32 = 180.0;

/// The gutter down the left of a labelled grid, carrying a row's name and its scale.
///
/// Narrower than a knob cell, which is what makes the arrangement pay: a grid that spent a
/// whole cell on its labels would give back the column it saves by not repeating them.
pub(crate) const GRID_LABEL_WIDTH: f32 = 62.0;

/// The heading over each column of a labelled grid.
pub(crate) const GRID_HEADING_HEIGHT: f32 = 15.0;

/// The four knobs that shape a sweep: Shape, Skew, Bias, Jitter.
///
/// A count rather than a width, because what the panels do with it is centre a run of that
/// many under a picture.
pub(crate) const SHAPE_KNOBS: usize = 4;

/// The section panels: how far the rows sit inside one, how round its corners are, how
/// much of the ground shows through it, and the gap to the next panel down.
pub(super) const PANEL_MARGIN: f32 = 8.0;
pub(super) const PANEL_RADIUS: u8 = 6;
pub(crate) const PANEL_GAP: f32 = 10.0;

/// Between a panel title and whatever shares its row.
///
/// Enough to read as two things, and not so much that a narrow front end's header
/// stretches past its widest section.
pub(super) const TITLE_GAP: f32 = 14.0;
pub(super) const PANEL_STROKE: f32 = 1.0;

/// The caption over a group of knobs inside a panel.
pub(super) const GROUP_CAPTION_HEIGHT: f32 = 13.0;

/// Size of the end labels under a knob and of the scope's axis figures.
///
/// Smaller than `SECONDARY_SIZE`: two numbers under every knob is a lot of text, and they
/// are a scale rather than a value. Here rather than in `knob` because the scope wants it
/// too.
pub(super) const END_SIZE: f32 = 9.5;

/// The copyright mark in the window's corner, and how far its corner sits from the
/// window's.
///
/// Smaller than every other text in the editor, which is the point: it is a signature and
/// not a label. The inset is under `WINDOW_MARGIN`, so the mark lands in the strip the
/// panels already leave clear and its descenders still have the room they need.
pub(super) const WATERMARK_SIZE: f32 = 8.0;
pub(super) const WATERMARK_INSET: f32 = 2.5;

/// What a panel's frame adds across: its margin and its hairline stroke, both sides.
#[cfg(test)]
pub(super) const PANEL_CHROME_X: f32 = 2.0 * (PANEL_MARGIN + PANEL_STROKE);

/// What one row actually needs, plus a little slack.
/// A row, measured rather than added up.
///
/// `ParamSlider` draws its value box at the width of the text in it, so a row is as wide
/// as its longest formatted value and no arithmetic here can know that. The widest in the
/// editor is "0.0 % of time" at 372.5 points; this is that, rounded up, and
/// `every_section_panel_is_the_same_width` is what notices when a new value outgrows it.
pub(super) const PANEL_WIDTH: f32 = 378.0;

/// A column is one panel wide. Nothing sits outside a panel any more, so these are the
/// same measurement seen from the two sides of the panel margin.
pub(super) const COLUMN_WIDTH: f32 = PANEL_WIDTH + 2.0 * (PANEL_MARGIN + PANEL_STROKE);

#[cfg(test)]
mod tests {
    use super::{COLUMN_WIDTH, PANEL_CHROME_X};
    use crate::editor::{clear_panel_widths, panel_widths};

    /// Every section's panel comes out the same width.
    ///
    /// Two failures in one check. Narrower than the rest is a section whose widest row is
    /// under `PANEL_WIDTH` and which did not get stretched to match, which reads as ragged
    /// edges down a column. *Wider* is a row that outgrew `PANEL_WIDTH`: `ParamSlider`
    /// sizes its value box to the text in it, so a reworded unit or a longer number is all
    /// it takes, and nothing else in the project would notice.
    #[test]
    fn every_section_panel_is_the_same_width() {
        clear_panel_widths();

        let params = crate::LabParams::default();
        // Wider and taller than the window, so no panel is squeezed by the window rather
        // than by its own contents: the question is what each section *wants*.
        let (_ctx, out, _) = crate::headless::frame(&params, (2400.0, 1600.0));
        let mut textures = out.textures_delta;
        textures.clear();

        let panels = panel_widths();
        assert!(
            panels.len() >= 9,
            "only {} panels were laid out, so this test is checking almost nothing",
            panels.len()
        );

        let odd: Vec<_> = panels
            .iter()
            .filter(|p| match p.asked {
                // A shrink-wrapped panel has no width to check against.
                None => false,
                Some(asked) => (p.width - asked - PANEL_CHROME_X).abs() > 0.5,
            })
            .collect();
        assert!(
            odd.is_empty(),
            "these panels did not come out at the width they asked for, plus {} points \
             of frame: {odd:?}. Wider means a row outgrew the width it was given; \
             narrower means the panel was not stretched to match.",
            PANEL_CHROME_X
        );
    }

    /// Every section heading fits its column on one line.
    ///
    /// `ui.label` wraps rather than clips, so a heading a pixel too wide becomes two lines
    /// and pushes everything under it down. Measured with egui's own font stack, so it is
    /// the width that will actually be laid out. `strong()` sets a colour and not a font,
    /// so Body is the right style.
    ///
    /// Read from `lab.rs`, so the list cannot drift from the layout. Were rustfmt to wrap a
    /// `section(` call the title would move to its own line and this scan would miss it,
    /// which `the_scan_finds_every_section_the_lab_draws` is there to catch.
    #[test]
    fn every_section_heading_fits_on_one_line() {
        let found = headings_in_source();
        assert!(
            !found.is_empty(),
            "the scan found no section titles in `lab.rs`"
        );

        let ctx = egui::Context::default();
        // Fonts are not built until a pass has run: there is no pixels_per_point before.
        //
        // The pass output has to be taken apart rather than dropped. It carries texture
        // deltas a real backend would upload, and dropping them unapplied panics.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        for title in found {
            let width = ctx.fonts_mut(|f| {
                f.layout_no_wrap(title.clone(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            });
            assert!(
                width <= COLUMN_WIDTH,
                "heading {title:?} lays out {width:.1} px wide against a {COLUMN_WIDTH} px \
                 column, so it will wrap onto a second line"
            );
        }
    }

    /// The scan above sees every section the panel lays out.
    ///
    /// Counted against what the layout actually drew, so a `section(` call that rustfmt
    /// wrapped cannot leave the heading test passing by measuring nothing.
    #[test]
    fn the_scan_finds_every_section_the_lab_draws() {
        // Built before the record is cleared: the first `LabParams` in a process lays the
        // panel out to measure its window, and that pass records panels too.
        let params = crate::LabParams::default();
        clear_panel_widths();
        let (_ctx, out, _) = crate::headless::frame(&params, (2400.0, 1600.0));
        let mut textures = out.textures_delta;
        textures.clear();

        // `frame_with` runs the layout twice, and each pass records every panel.
        assert_eq!(
            2 * headings_in_source().len(),
            panel_widths().len(),
            "the scan of `lab.rs` and the layout disagree on how many sections there are: \
             check whether a `section(` call has been wrapped"
        );
    }

    /// The section titles, read from `lab.rs`.
    ///
    /// Including the boxes the Lab draws through `taps.rs`: each engine box takes its title
    /// from a tuple that opens with it, the sweep box from its first argument, and the
    /// medium box is always "Medium".
    fn headings_in_source() -> Vec<String> {
        let quoted = |rest: &str| rest.split('"').nth(1).map(str::to_owned);
        include_str!("lab.rs")
            .lines()
            .map(str::trim_start)
            .filter(|body| !body.starts_with("//"))
            .filter_map(|body| {
                if let Some(rest) = body.strip_prefix("section(ui, ") {
                    quoted(rest)
                } else if let Some(rest) = body.strip_prefix("engine_mod(ui, ") {
                    quoted(rest)
                } else if body.starts_with("\"Engine ") {
                    quoted(body)
                } else if body.starts_with("engine_medium(") {
                    Some("Medium".to_owned())
                } else {
                    None
                }
            })
            .collect()
    }
}
