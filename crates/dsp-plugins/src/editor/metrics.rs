//! Every size the editor lays out against, and the height model the window comes from.
//!
//! Labels are added with `add_sized` at a fixed `LABEL_WIDTH` and every column is the same
//! computed `COLUMN_WIDTH`. `set_min_width` on an inner column cannot widen the window, so
//! a width picked by eye clips its contents rather than growing the frame.
//!
//! The row counts are hand-written, and checked against `lab.rs` by the tests below
//! because nothing reads the columns at run time.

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

/// The four knobs that shape a sweep: Shape, Skew, Bias, Jitter.
///
/// A count rather than a width, because what the panels do with it is centre a run of that
/// many under a picture.
pub(crate) const SHAPE_KNOBS: usize = 4;

/// The section panels: how far the rows sit inside one, how round its corners are, how
/// much of the ground shows through it, and the gap to the next panel down.
pub(super) const PANEL_MARGIN: f32 = 8.0;
pub(super) const PANEL_RADIUS: u8 = 6;
pub(super) const PANEL_ALPHA: u8 = 150;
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

/// What a panel costs a column beyond the rows inside it.
pub(super) const PANEL_CHROME: f32 = 2.0 * PANEL_MARGIN + PANEL_GAP;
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

/// The three columns side by side, which is how wide the editor really is. The region map
/// is capped to it so the whole thing reads as one block rather than a wide strip under a
/// narrow one. It was four until Notes went under Structure: a column holding one
/// paragraph spent a quarter of the window on it.
pub(super) const COLUMNS: f32 = 3.0;
pub(super) const COLUMNS_WIDTH: f32 = COLUMNS * COLUMN_WIDTH + (COLUMNS - 1.0) * ROW_SPACING;

/// A column is one panel wide. Nothing sits outside a panel any more, so these are the
/// same measurement seen from the two sides of the panel margin.
pub(super) const COLUMN_WIDTH: f32 = PANEL_WIDTH + 2.0 * (PANEL_MARGIN + PANEL_STROKE);

/// What the layout needs: the columns, the margin now that it is real, and an allowance
/// for the two separators and a scrollbar. That allowance was 80 while it also stood in
/// for a margin that was never applied, so this figure is unchanged.
///
/// This sizes the window no longer. [`WINDOW`] does, and this is what gets checked against
/// it: a layout that outgrows the window has content off the edge of it, which
/// `the_layout_fits_the_window` fails on.
///
/// Nothing draws from these two: they are the layout model, and their only consumer is
/// the test that checks it fits the window. Keeping them out of `cfg(test)` keeps the
/// arithmetic beside the constants it is made of.
#[allow(dead_code)]
pub(super) const CONTENT_WIDTH: u32 = (COLUMNS_WIDTH + 2.0 * WINDOW_MARGIN as f32) as u32;

/// The ground the whole editor is drawn on.
///
/// Flat. It was a 2-bit noise field baked in as a 2.9 MB PNG and uploaded as a seven
/// megabyte texture, which is gone for two reasons: the texture was cached for the life of
/// the editor and did not survive the graphics context being recreated, so a host that
/// reset the device left the editor on bare grey until it was reopened; and the artwork
/// was most of the binary.
///
/// The value is what the old missing-artwork fallback used, so this is the ground the
/// editor already fell back to whenever the file would not decode.
pub(crate) const GROUND: egui::Color32 = egui::Color32::from_gray(32);

/// The window the Lab opens at.
///
/// The artwork once decided this, because a photograph cannot be resized without either
/// softening it or leaving the window partly uncovered. With the ground generated rather
/// than photographed, and painted rather than decoded, there is no artwork left to have an
/// opinion: this is simply the size the columns want. `README.md`. It came down from 1080 when the Lab became
/// a dual delay and a reverb: the tremolo, the micropitch and the gate took three
/// panels with them, and the tap train a row. 780 is the first height that fits, so
/// this keeps a row of headroom rather than sitting on the limit.
///
/// `every_computed_window_is_a_fixed_point` is what holds it to that, the layout's own
/// measurement has to come back to these two numbers.
pub const WINDOW: (u32, u32) = (1260, 940);
pub(super) const WIDTH: u32 = WINDOW.0;
pub(super) const HEIGHT: u32 = WINDOW.1;

/// One section heading: a label plus its spacing.
pub(super) const HEADING_HEIGHT: f32 = 26.0;
/// The Notes block, one wrapped paragraph, the other two sitting on the controls they
/// describe. At SECONDARY_SIZE rather than egui's
/// 9 pt small, which makes them taller as well as legible.
pub(super) const NOTES_HEIGHT: f32 = 88.0;

/// What a column needs, from its row, knob-row and heading counts.
pub(super) const fn column_height(
    rows: f32,
    knob_rows: f32,
    group_rows: f32,
    headings: f32,
    extra: f32,
) -> f32 {
    // `headings` counts sections, and every section is now a panel: its margins, its gap
    // to the next, and its heading. Leaving the panel out is what made the model read
    // 61 px short of the truth when the panels went in.
    rows * (ROW_HEIGHT + ROW_SPACING)
        + knob_rows * KNOB_CELL_HEIGHT
        + group_rows * (KNOB_CELL_HEIGHT + GROUP_CAPTION_HEIGHT)
        + headings * (HEADING_HEIGHT + PANEL_CHROME)
        + extra
}

/// Taller of two, since `f32::max` is not a `const fn`.
pub(super) const fn taller(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// Every column is modelled and the window takes the tallest, so a row moving between
/// columns cannot silently pick the wrong one. `README.md` is why all three.
///
/// `the_column_counts_match_the_layout` reads `lab.rs` and recounts them, so a row added
/// without updating these fails the suite rather than quietly resizing the window.
///
/// Knob rows count as rows of up to `KNOBS_PER_ROW`, one group at a time, because each
/// `knobs` block wraps on its own: two groups of two are two rows, not one. Only the last
/// column carries the Notes block, and every selector is one row.
pub(super) const COLUMN_ROWS: [f32; 3] = [1.0, 4.0, 0.0];
pub(super) const COLUMN_KNOB_ROWS: [f32; 3] = [3.0, 2.0, 0.0];
pub(super) const COLUMN_GROUP_ROWS: [f32; 3] = [2.0, 1.0, 4.0];
pub(super) const COLUMN_HEADINGS: [f32; 3] = [2.0, 3.0, 1.0];
/// The band across the top, which the section scan sees but no column holds.
#[cfg(test)]
pub(super) const BAND_HEADINGS: f32 = 2.0;
/// The band: a heading, its knob rows, and the panel around them. One row, because the
/// feed matrix is drawn as a single run of knobs.
#[cfg(test)]
pub(super) const SIGNAL_PATH_ROWS: f32 = 1.0;
#[cfg(test)]
pub(super) const BAND_HEIGHT: f32 =
    HEADING_HEIGHT + SIGNAL_PATH_ROWS * KNOB_CELL_HEIGHT + PANEL_CHROME;
pub(super) const fn modelled(i: usize, extra: f32) -> f32 {
    column_height(
        COLUMN_ROWS[i],
        COLUMN_KNOB_ROWS[i],
        COLUMN_GROUP_ROWS[i],
        COLUMN_HEADINGS[i],
        extra,
    )
}
pub(super) const COLUMN_1: f32 = modelled(0, 0.0);
pub(super) const COLUMN_2: f32 = modelled(1, NOTES_HEIGHT);
// The modulation picture, which is not a row of any kind the counter knows: it is
// drawn straight into the panel between the early sweep and the three late pairs.
pub(super) const COLUMN_3: f32 = modelled(2, SCOPE_HEIGHT + SCOPE_KNOB_GAP);
pub(super) const TALLEST_COLUMN: f32 = taller(taller(COLUMN_1, COLUMN_2), COLUMN_3);
/// The title row and the three pickers that share it: one row and no rule.
///
/// The window margin is counted in `CONTENT_HEIGHT` rather than here, and `SLACK` absorbs
/// what the title row itself comes to.
pub(super) const CHROME_HEIGHT: f32 = 22.0 + PANEL_CHROME;
/// Slack, these being estimates of what egui will lay out. Too tall costs nothing and too
/// short hides a section.
pub(super) const SLACK: f32 = 40.0;
#[allow(dead_code)]
pub(super) const CONTENT_HEIGHT: u32 =
    (TALLEST_COLUMN + CHROME_HEIGHT + SLACK + 2.0 * WINDOW_MARGIN as f32) as u32;

#[cfg(test)]
mod tests {
    use super::{
        COLUMN_GROUP_ROWS, COLUMN_HEADINGS, COLUMN_KNOB_ROWS, COLUMN_ROWS, COLUMN_WIDTH,
        PANEL_CHROME_X,
    };
    use crate::editor::widgets::KNOBS_PER_ROW;
    use crate::editor::{clear_panel_widths, panel_widths};

    /// Counts the rows and headings each column actually lays out, by reading `lab.rs`.
    ///
    /// The window height is derived from hand-written counts, and nothing reads the columns
    /// at run time, so this reads the source instead.
    fn counted() -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
        let source = include_str!("lab.rs");
        let (mut rows, mut headings) = (Vec::new(), Vec::new());
        let mut knob_rows: Vec<f32> = Vec::new();
        let mut group_rows: Vec<f32> = Vec::new();
        let mut group = 0usize;
        let mut captioned = false;
        for line in source.lines() {
            let body = line.trim_start();
            // The call name and nothing more. `row(ui, "` looks safer and is not: rustfmt
            // wraps a call that runs past `max_width`, so the fuller pattern counts one
            // row fewer and fails pointing at the layout when the formatting moved.
            //
            // Definitions start with `fn ` and so cannot match. Doc comments are skipped
            // because they describe these very patterns.
            if line.starts_with("///") || body.starts_with("///") {
                continue;
            }
            if body.starts_with("column(") {
                if let Some(slot) = rows.len().checked_sub(1) {
                    flush(
                        &mut knob_rows,
                        &mut group_rows,
                        slot,
                        &mut group,
                        &mut captioned,
                    );
                }
                rows.push(0.0);
                knob_rows.push(0.0);
                group_rows.push(0.0);
                headings.push(0.0);
                continue;
            }
            let Some(slot) = rows.len().checked_sub(1) else {
                continue;
            };
            if body.starts_with("section(") {
                headings[slot] += 1.0;
            }
            let is_row = [
                "row(",
                "toggle(",
                "choice(",
                "dropdown(",
                "region_row(",
                "go_to_row(",
                "monitor_row(",
                "toggle_pair(",
            ]
            .iter()
            .any(|call| body.starts_with(call));
            if is_row {
                rows[slot] += 1.0;
            }
            // Each `knobs(` opens a group that wraps on its own, so the group's knobs
            // are tallied and turned into rows when the next group or column starts.
            // `monitor_row(` is matched above and `knobs(` below, so neither can be
            // taken for a `knob(`.
            if body.starts_with("knobs(") {
                flush(
                    &mut knob_rows,
                    &mut group_rows,
                    slot,
                    &mut group,
                    &mut captioned,
                );
            } else if body.starts_with("group(") {
                captioned = true;
            } else if body.starts_with("knob(") || body.starts_with("dual_knob(") {
                group += 1;
            }
        }
        if let Some(slot) = rows.len().checked_sub(1) {
            flush(
                &mut knob_rows,
                &mut group_rows,
                slot,
                &mut group,
                &mut captioned,
            );
        }
        (rows, knob_rows, group_rows, headings)
    }

    /// Turn a finished run of knobs into the rows it wraps into, counting it as
    /// captioned rows when the run held any `group`: those rows are taller.
    fn flush(
        knob_rows: &mut [f32],
        group_rows: &mut [f32],
        slot: usize,
        group: &mut usize,
        captioned: &mut bool,
    ) {
        if *group > 0 {
            let into = if *captioned { group_rows } else { knob_rows };
            into[slot] += group.div_ceil(KNOBS_PER_ROW) as f32;
            *group = 0;
        }
        *captioned = false;
    }

    #[test]
    fn the_column_counts_match_the_layout() {
        let (rows, knob_rows, group_rows, headings) = counted();
        assert_eq!(
            rows.len(),
            COLUMN_ROWS.len(),
            "found {} columns in the layout but {} are modelled",
            rows.len(),
            COLUMN_ROWS.len()
        );
        assert_eq!(
            rows.as_slice(),
            COLUMN_ROWS.as_slice(),
            "rows per column have changed: update COLUMN_ROWS, and check which column is \
             now tallest"
        );
        assert_eq!(
            knob_rows.as_slice(),
            COLUMN_KNOB_ROWS.as_slice(),
            "knob rows per column have changed: update COLUMN_KNOB_ROWS"
        );
        assert_eq!(
            group_rows.as_slice(),
            COLUMN_GROUP_ROWS.as_slice(),
            "captioned knob rows per column have changed: update COLUMN_GROUP_ROWS"
        );
        assert_eq!(
            headings.as_slice(),
            COLUMN_HEADINGS.as_slice(),
            "section headings per column have changed: update COLUMN_HEADINGS"
        );
    }

    /// The reason the counts matter: the window is sized from the tallest column, so a
    /// column being modelled short hides whatever sits at the bottom of it.
    #[test]
    fn the_window_is_sized_for_the_tallest_column() {
        let tallest = super::TALLEST_COLUMN;
        for (i, height) in [super::COLUMN_1, super::COLUMN_2, super::COLUMN_3]
            .iter()
            .enumerate()
        {
            assert!(
                *height <= tallest,
                "column {} needs {height} px but the window models {tallest}",
                i + 1
            );
        }
        assert!(
            super::CONTENT_HEIGHT as f32 >= tallest,
            "the content allowance is shorter than its tallest column"
        );
    }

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

    /// The layout fits the window, across and down, measured rather than modelled.
    ///
    /// The question is put to egui: `headless::frame` runs the real layout and reports what
    /// the scroll area's contents came to, which is not an estimate of anything. The model
    /// is checked against this measurement by the test below, never the other way round,
    /// for the reason in `DEAD-ENDS.md`.
    #[test]
    fn the_layout_fits_the_window() {
        let params = crate::LabParams::default();
        let (_ctx, mut out, content) =
            crate::headless::frame(&params, (super::WIDTH as f32, super::HEIGHT as f32));
        // epaint panics on a dropped unapplied delta, and nothing here rasterises.
        out.textures_delta.clear();

        assert!(
            content.x <= super::WIDTH as f32,
            "the columns lay out {} points across but the window is {}: nothing scrolls \
             sideways, so this is content drawn off the edge of the picture",
            content.x,
            super::WIDTH
        );

        let furniture =
            super::CHROME_HEIGHT + super::BAND_HEIGHT + 2.0 * super::WINDOW_MARGIN as f32;
        let room = super::HEIGHT as f32 - furniture;
        assert!(
            content.y <= room,
            "the columns lay out {} points down, and the chrome and band leave {room} of \
             {}: the bottom of the tallest column is off the window",
            content.y,
            super::HEIGHT
        );
    }

    /// The model is a lower bound on the measurement, and within `SLACK` of it.
    ///
    /// Nothing outside these tests reads `TALLEST_COLUMN`, but the counts that feed it are
    /// what notice a section added without updating the layout. Two claims:
    ///
    /// * It never *over*-states what the columns need, or a layout that fits would be
    ///   reported as too tall.
    /// * It is short by no more than `SLACK`, which is the whole of what that constant
    ///   promises. The gap is 34.75 against a slack of 40, so if a layout change pushes it
    ///   over, the answer is to find the row type the model undercounts rather than to
    ///   raise `SLACK`.
    #[test]
    fn the_height_model_stays_within_its_own_slack_of_the_measurement() {
        let params = crate::LabParams::default();
        let (_ctx, mut out, content) =
            crate::headless::frame(&params, (super::WIDTH as f32, super::HEIGHT as f32));
        // epaint panics on a dropped unapplied delta, and nothing here rasterises.
        out.textures_delta.clear();

        let modelled = super::TALLEST_COLUMN;
        assert!(
            modelled <= content.y,
            "the model says the columns need {modelled} points but they lay out in \
             {}: it is over-stating, so a layout that fits would be called too tall",
            content.y
        );
        assert!(
            content.y - modelled <= super::SLACK,
            "the model says {modelled} where the columns lay out {}, short by {}, which \
             is past the {} of slack it allows itself: find the row type it undercounts",
            content.y,
            content.y - modelled,
            super::SLACK
        );
    }

    /// The section titles, read from `lab.rs` so the list cannot drift from the layout.
    fn headings_in_source() -> Vec<String> {
        include_str!("lab.rs")
            .lines()
            .map(str::trim_start)
            .filter(|body| !body.starts_with("///"))
            .filter_map(|body| body.strip_prefix("section(ui, "))
            .filter_map(|rest| rest.split('"').nth(1).map(str::to_owned))
            .collect()
    }

    /// Every section heading fits its column on one line.
    ///
    /// `ui.label` wraps rather than clips, so a heading a pixel too wide becomes two
    /// lines, the column grows, and `HEADING_HEIGHT` is quietly wrong, the same silent
    /// height error `COLUMN_ROWS` guards, arriving by a route that counting rows cannot
    /// see. Two headings at 25 characters is what makes this worth measuring rather than
    /// estimating.
    ///
    /// Measured with egui's own font stack, so it is the width that will actually be laid
    /// out. `strong()` sets a colour and not a font, so Body is the right style.
    #[test]
    fn every_section_heading_fits_on_one_line() {
        let found = headings_in_source();
        let modelled: f32 = COLUMN_HEADINGS.iter().sum::<f32>() + super::BAND_HEADINGS;
        // Ties this to the counted invariant: were rustfmt to wrap a `section(` call, the
        // title would move to its own line and the scan above would miss it. Without this
        // the test would then pass by measuring nothing.
        assert_eq!(
            found.len() as f32,
            modelled,
            "scanned {} section titles but {modelled} headings are modelled, so the scan \
             is missing some: check whether a `section(` call has been wrapped",
            found.len()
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
}
