//! The knob: the one continuous control this editor paints itself.
//!
//! Its own file because it is what gets reached for by hand: the geometry, the gesture
//! travel and the painting are all here, and nothing in here knows what a panel or a
//! column is.
//!
//! What a knob answers to, and why each gesture is the way it is, is on [`knob`].

use nice_plug::prelude::*;

use super::super::metrics::{cell_width, GROUP_CAPTION_HEIGHT, ROW_SPACING};
use super::super::theme;
use super::switch::corner_switch;
use super::text::{explain, secondary, tertiary};

/// Close to `KNOB_WIDTH` on purpose. The end labels sit at the two ends of the arc, so a
/// dial much narrower than its cell puts them out past the dial where they read as the
/// neighbouring knob's rather than this one's.
pub(crate) const KNOB_DIAMETER: f32 = 52.0;

/// The cell a knob occupies across, which is wider than the dial: the labels under it are
/// what set this, not the dial.
pub(crate) const KNOB_WIDTH: f32 = 78.0;

/// How much narrower the value readout is than the cell it sits in.
///
/// The readout is a filled pill, so two in neighbouring cells touch unless something holds
/// them apart, and a row of them edge to edge reads as one long bar. Taken off the readout
/// rather than added to the cell: widening the cell widens the pill with it.
const KNOB_PILL_INSET: f32 = 12.0;

/// The value readout's own width.
const KNOB_PILL_WIDTH: f32 = KNOB_WIDTH - KNOB_PILL_INSET;

/// The label and the value readout. Shorter than `ROW_HEIGHT`: a knob cell stacks four
/// things, so a couple of points each is a row of knobs per column.
pub(crate) const KNOB_TEXT_HEIGHT: f32 = 16.0;

/// How thick the track and the filled arc are drawn.
const KNOB_TRACK: f32 = 4.0;

/// The row of end labels under the dial.
pub(crate) const END_HEIGHT: f32 = 12.0;

/// How many knobs fit across a panel: `KNOBS_PER_ROW * KNOB_WIDTH` plus the spacing
/// between them must stay inside `PANEL_WIDTH`, which the layout test checks.
pub(crate) const KNOBS_PER_ROW: usize = 4;

/// The gap `knobs` leaves under each wrapped row.
const KNOB_ROW_GAP: f32 = 4.0;

const KNOBS_ROW_WIDTH: f32 = cell_width(KNOBS_PER_ROW);

/// The fraction of a turn left open at the bottom of the dial.
const KNOB_GAP_TURNS: f32 = 0.28;

/// Pixels of vertical travel for the full range, so a bigger number is a slower control.
const COARSE_DRAG: f32 = 200.0;
const FINE_DRAG: f32 = 1600.0;

/// Wheel travel for the full range, in scroll units. One notch is about 50 of them, so
/// coarse is roughly forty notches end to end and fine is eight times slower.
const COARSE_WHEEL: f32 = 2000.0;
const FINE_WHEEL: f32 = 16000.0;

/// How far the end labels are lifted into the dial's own lower corners.
///
/// The arc leaves `KNOB_GAP_TURNS` of a turn open at the bottom, so its two ends stop
/// short of the dial's lowest point and the space below them is empty. The scale sits in
/// that space rather than under the whole dial.
///
/// Written out rather than computed because the height model is a `const fn` and `cos` is
/// not available at compile time. It is `KNOB_DIAMETER / 2` less the height of an arc end
/// above the centre, which `the_lift_is_the_arc_s_own_geometry` checks it against.
///
/// It has to be one fact: `knob_ends` moves the labels by it and the height model takes the
/// same amount off every knob row, so lifting the labels without telling the model
/// over-states each row by ten points.
const END_LIFT: f32 = 10.7;

/// One row of knobs: the dial, its end labels, its name and its value, plus the gap
/// `knobs` leaves under each wrapped row.
///
/// Public because `metrics::cells` states a picture.s height in these. That is the only
/// thing outside this file that has any business knowing a knob.s dimensions, which is why
/// it is the only one exported.
pub(crate) const KNOB_CELL_HEIGHT: f32 =
    KNOB_DIAMETER + END_HEIGHT + 2.0 * KNOB_TEXT_HEIGHT + 3.0 * KNOB_ROW_GAP - END_LIFT;

/// Between the four dials of a quad, across and down.
const QUAD_GAP: f32 = 4.0;

/// How thick a quad's track is drawn.
///
/// Thinner than `KNOB_TRACK`, which at a tenth of this dial's radius would close the arc
/// into a disc. Shrinking the dial without shrinking its stroke is what makes a
/// miniaturised control read as a blob.
const QUAD_TRACK: f32 = 2.5;

/// Where a dial's lit arc grows from, and whether the origin is marked.
///
/// Three cases and not a number, because the tick belongs to one of them. A signed range
/// marks its zero, so a dial sitting at zero shows where zero is even with no arc; the
/// other two origins are the ends of the travel, where a tick would be marking the stop
/// the track already ends at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum ArcOrigin {
    /// From the low end, which is what most dials do.
    Low,
    /// From the high end: the arc is the part the dial has **taken away**.
    High,
    /// From a value inside the travel, marked with a tick.
    Marked(f32),
}

impl ArcOrigin {
    /// Where the arc starts, as a share of the travel.
    fn from(self) -> f32 {
        match self {
            ArcOrigin::Low => 0.0,
            ArcOrigin::High => 1.0,
            ArcOrigin::Marked(at) => at,
        }
    }
}

/// What a dial needs of a parameter beyond [`Param`]: where its arc grows from.
///
/// A trait because `Param` cannot say what its plain value is, so a generic dial has no way
/// to ask where zero sits.
pub(crate) trait DialParam: Param {
    /// Where zero falls along the travel, for a range with values on both sides of it.
    ///
    /// Zero as the dial reads it: a gain shown in decibels has its zero at unity.
    fn zero(&self) -> Option<f32> {
        None
    }
}

impl DialParam for FloatParam {
    fn zero(&self) -> Option<f32> {
        let signed = self.preview_plain(0.0) < 0.0 && self.preview_plain(1.0) > 0.0;
        if signed {
            return Some(self.preview_normalized(0.0));
        }
        // A gain's plain value is never negative, so only its readout says it is signed.
        if self.unit() != " dB" {
            return None;
        }
        let reads = |at: f32| self.normalized_value_to_string(at, false).parse::<f32>();
        let signed = reads(0.0).is_ok_and(|db| db < 0.0) && reads(1.0).is_ok_and(|db| db > 0.0);
        signed
            .then(|| self.string_to_normalized_value("0"))
            .flatten()
    }
}
/// A note division, as the synced half of a time knob (`knob_switched`): the same dial reads
/// milliseconds or a division, as a delay's time knob does on hardware.
impl DialParam for EnumParam<crate::units::TempoDivision> {}

/// The intervals a tail's voices are fed back at, which run in order from one end to the
/// other, so a turn walks them as it walks a range.
impl DialParam for EnumParam<crate::params::FeedInterval> {}

/// A run of knobs, flowing into as many rows as they need.
///
/// `horizontal_wrapped` rather than a hand-rolled grid: each knob allocates a fixed
/// `KNOB_WIDTH`, so egui's own wrapping puts `KNOBS_PER_ROW` of them in a panel and the
/// count is never written down twice. A section can hold several of these and each wraps on
/// its own, which keeps a group of two off the end of a group of four.
pub(crate) fn knobs(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(ROW_SPACING, KNOB_ROW_GAP);
        // Wrapping at a stated width rather than at whatever the panel happens to be:
        // a row holds `KNOBS_PER_ROW` and no more, which is only true if the layout
        // cannot fit a fifth one in when a panel is roomy.
        ui.set_max_width(KNOBS_ROW_WIDTH);
        body(ui);
    });
    ui.add_space(KNOB_ROW_GAP);
}

/// A run of knobs on one line, however many it is handed.
///
/// [`knobs`] wraps at [`KNOBS_PER_ROW`], which an Output box cannot have: the bar that
/// reports what that box's knobs did is a cell like any other, and wrapped onto a row of
/// its own it reads as a second subject rather than as the row's own reading. Spaced as
/// [`knobs`] is, so a row that stops wrapping does not also change width.
pub(crate) fn knob_row(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(ROW_SPACING, KNOB_ROW_GAP);
        body(ui);
    });
    ui.add_space(KNOB_ROW_GAP);
}

/// What a cell draws around its dial.
///
/// One spelling rather than a wrapper per combination, which is the move `select.rs`
/// already made for the five ways of picking one of a set. A grid that carries its names
/// on its edges wants a cell with no name; a quad wants the dial and the gestures with no
/// cell at all. Both are this struct with a field changed, where each would otherwise be
/// another near-copy of one function.
#[derive(Clone, Copy)]
pub(crate) struct KnobCell<'a> {
    /// The name under the dial, where the cell carries it rather than an edge.
    label: Option<&'a str>,
    /// Whether the parameter's two ends are drawn under the dial.
    ends: bool,
    /// Whether the value readout is drawn.
    value: bool,
    /// A dial that is greyed out and will not move.
    enabled: bool,
    /// The switch in the dial's upper-left corner.
    switch: Option<&'a BoolParam>,
    /// Where the arc grows from, when the parameter's own answer is not the one wanted.
    origin: Option<ArcOrigin>,
}

impl<'a> KnobCell<'a> {
    /// The whole cell: a name, a scale and a readout.
    pub(crate) fn named(label: &'a str) -> Self {
        KnobCell {
            label: Some(label),
            ends: true,
            value: true,
            enabled: true,
            switch: None,
            origin: None,
        }
    }

    /// The same cell with no name, for a grid whose edges carry the names instead.
    pub(crate) fn bare() -> Self {
        KnobCell {
            label: None,
            ..KnobCell::named("")
        }
    }

    pub(crate) fn enabled(self, enabled: bool) -> Self {
        KnobCell { enabled, ..self }
    }

    pub(crate) fn ends(self, ends: bool) -> Self {
        KnobCell { ends, ..self }
    }

    /// Grow the arc from the high end, so it draws what the dial has taken away.
    ///
    /// For an upper bound, where lighting from the low end would draw the part that is
    /// *kept* while the dial beside it draws the part that is *dropped*, and the pair
    /// would be saying opposite things with the same mark.
    pub(crate) fn lit_from_top(self) -> Self {
        KnobCell {
            origin: Some(ArcOrigin::High),
            ..self
        }
    }

    pub(crate) fn switch(self, switch: &'a BoolParam) -> Self {
        KnobCell {
            switch: Some(switch),
            ..self
        }
    }

    /// How tall this cell comes to.
    ///
    /// Stated as what a full cell costs less the parts it leaves out, rather than summed
    /// from scratch: [`KNOB_CELL_HEIGHT`] is the figure the editor's height model is built
    /// on, and a second sum beside it is a second thing to keep true.
    pub(crate) const fn height(&self) -> f32 {
        let mut h = KNOB_CELL_HEIGHT;
        if self.label.is_none() {
            h -= KNOB_TEXT_HEIGHT;
        }
        if !self.value {
            h -= KNOB_TEXT_HEIGHT;
        }
        if !self.ends {
            h -= END_HEIGHT - END_LIFT;
        }
        h
    }
}

/// A knob, as the sixth primitive beside `row`, `toggle`, `choice`, `dropdown` and
/// `monitor_row`.
///
/// Written rather than taken from a crate, for the reason in `DEAD-ENDS.md`: what a crate
/// would have saved is the arc, and none of what follows is about drawing.
///
/// The bar is `ParamSlider`, not a circle. A control that looks better and does less is a
/// downgrade, so this carries the same gestures:
///
/// * **begin / set / end** around every change, which is what lets a host record it as
///   automation. A control that omits them works under the mouse and is invisible to
///   automation, which is a bug this project has had.
/// * **the wheel**, on hover and without clicking first, which is what this project
///   asked for and what most plugin knobs do.
/// * **drag** to change, vertically. A circular drag is harder to aim and no more
///   expressive at this size.
/// * **shift-drag** for fine adjustment, at `FINE_DRAG`.
/// * **double-click or ctrl-click** to reset: to the centre tick on a signed dial, and to
///   the default on any other.
/// * **click the value to type one**, which is the expensive one and the reason this is
///   not thirty lines. The entry buffer lives in egui memory keyed by the widget's own id
///   *and its parameter's name*, so two knobs cannot share one. See [`entry_id`].
///
/// The gestures themselves are [`dial`], which is what a quad reaches for: four of them in
/// one cell is four dials, not four knobs, and the part worth sharing is this list.
pub(crate) fn knob<P: DialParam>(ui: &mut egui::Ui, label: &str, param: &P, setter: &ParamSetter) {
    knob_cell(ui, param, setter, KnobCell::named(label));
}

/// A knob that is greyed out and will not move when `enabled` is false.
///
/// For a control genuinely not in the signal path at some other control's current setting,
/// such as Character with the flavour on Clean. A control that turns and does nothing,
/// saying nothing about why, is worse than one that visibly cannot turn. ADR-0029 is
/// untouched: the editor is reporting a branch the audio code already has.
pub(crate) fn knob_enabled<P: DialParam>(
    ui: &mut egui::Ui,
    label: &str,
    param: &P,
    setter: &ParamSetter,
    enabled: bool,
) {
    knob_cell(ui, param, setter, KnobCell::named(label).enabled(enabled));
}

/// One cell holding two parameters and the switch that picks between them.
///
/// The delay's Sync is a row of its own because it speaks for two knobs at once; a sweep
/// has one rate, so a row would put the cause a column away from the effect.
///
/// It costs no height: the dial is a circle in a square cell, so its upper corners are
/// space the layout has already paid for, as [`knob_ends`] takes the lower two. Nothing
/// here is allocated, so the height model is untouched.
pub(crate) fn knob_switched<A: DialParam, B: DialParam>(
    ui: &mut egui::Ui,
    label: &str,
    off: &A,
    on: &B,
    switch: &BoolParam,
    setter: &ParamSetter,
) {
    let spec = KnobCell::named(label).switch(switch);
    if switch.value() {
        knob_cell(ui, on, setter, spec);
    } else {
        knob_cell(ui, off, setter, spec);
    }
}

/// A knob with a link in its corner, greyed out while the link holds it.
///
/// For the right-hand half of a pair whose left half can drive it: the switch is on the
/// knob it governs, so the cause is in the same cell as the effect and the panel is two
/// rows shorter. [`knob_switched`] is the same corner for a different job, picking which of
/// two parameters the dial shows rather than whether the dial is in charge at all.
///
/// The dial is disabled while linked because the value it shows is then computed, and a
/// knob that can be turned to a number the next repaint overwrites is worse than one that
/// visibly cannot turn. The switch stays live, which is the whole reason [`knob_cell`] dims the
/// cell *after* drawing it.
pub(crate) fn knob_linked<P: DialParam>(
    ui: &mut egui::Ui,
    label: &str,
    param: &P,
    link: &BoolParam,
    setter: &ParamSetter,
) {
    let spec = KnobCell::named(label).enabled(!link.value()).switch(link);
    knob_cell(ui, param, setter, spec);
}

/// A knob whose arc grows from the high end: see [`KnobCell::lit_from_top`].
pub(crate) fn knob_from_top<P: DialParam>(
    ui: &mut egui::Ui,
    label: &str,
    param: &P,
    setter: &ParamSetter,
) {
    knob_cell(ui, param, setter, KnobCell::named(label).lit_from_top());
}

/// One parameter in one cell, drawn to [`KnobCell`]'s description of it.
pub(crate) fn knob_cell<P: DialParam>(
    ui: &mut egui::Ui,
    param: &P,
    setter: &ParamSetter,
    spec: KnobCell<'_>,
) {
    // A cell of exactly the size it will occupy, rather than a `vertical` that reports its
    // width only once its contents are in. `horizontal_wrapped` decides whether the next
    // widget fits before drawing it, so a container that cannot say how wide it is never
    // wraps: six knobs run a 378-point panel out to 480.
    let size = egui::vec2(KNOB_WIDTH, spec.height());
    let layout = egui::Layout::top_down(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        // Inside the cell, never around it: `add_enabled_ui` cannot say how wide it is
        // until its contents are in, so wrapping stops happening and a four-knob row runs
        // on to six. `every_section_panel_is_the_same_width` catches it.
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.set_min_width(KNOB_WIDTH);
        ui.set_max_width(KNOB_WIDTH);

        let (rect, response) = ui.allocate_exact_size(
            egui::Vec2::splat(KNOB_DIAMETER),
            egui::Sense::click_and_drag(),
        );
        // Centred in the column rather than left-aligned: a row of knobs reads as a row
        // only if their centres line up with their labels.
        let rect = egui::Rect::from_center_size(
            egui::pos2(ui.min_rect().center().x, rect.center().y),
            rect.size(),
        );

        // Before the cell is dimmed, which is why the dimming is down here: the switch is
        // often what would *undo* the dimming, so a disabled cell including it would be a
        // knob greyed out by a link with no way to unlink it.
        if let Some(switch) = spec.switch {
            corner_switch(ui, rect, response.id, switch, setter);
        }
        if !spec.enabled {
            ui.disable();
        }

        let look = DialLook {
            track: KNOB_TRACK,
            enabled: spec.enabled,
            origin: spec.origin,
        };
        dial(ui, rect, response, look, param, setter);

        if spec.ends {
            knob_ends(ui, param, END_LIFT);
        }
        if let Some(label) = spec.label {
            ui.add_sized(
                [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
                egui::Label::new(secondary(ui, label)).truncate(),
            );
        }
        if spec.value {
            knob_value(ui, param, setter, None);
        }
    });
}

/// One dial: the gestures, the clamp and the arc, at whatever size it is handed.
///
/// Separate from [`knob_cell`] because a quad has four of these and one cell, so the part they
/// share is the gesture list on [`knob`] and not the labels around it. The rect is the
/// caller's, since a dial in a quad is placed by the block it sits in rather than by a
/// layout of its own.
/// How a dial is drawn, as against what it is drawn from.
#[derive(Clone, Copy)]
struct DialLook {
    /// How thick the arc is.
    track: f32,
    /// Whether gestures reach the parameter. A disabled dial still draws.
    enabled: bool,
    /// Where the arc grows from, or `None` to ask the parameter.
    origin: Option<ArcOrigin>,
}

fn dial<P: DialParam>(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: egui::Response,
    look: DialLook,
    param: &P,
    setter: &ParamSetter,
) {
    let origin = match look.origin {
        Some(origin) => origin,
        None => param.zero().map_or(ArcOrigin::Low, ArcOrigin::Marked),
    };

    // Where this knob's turn has got to, kept between frames: a stepped parameter snaps,
    // so reading it back each frame threw away every movement smaller than half a step.
    let turn_id = response.id.with("turn");
    let last = ui.ctx().data(|d| d.get_temp::<Turn>(turn_id));
    let now = param.unmodulated_normalized_value();
    let snap = |n: f32| param.preview_normalized(param.preview_plain(n));
    let turned = |delta: f32, travel: f32| {
        let t = turn(last, now, delta, travel, snap);
        ui.ctx().data_mut(|d| d.insert_temp(turn_id, t));
        t.at
    };

    // The wheel turns the knob under the pointer, with no click first. Taken before
    // the drag arm because the two are independent: you can wheel a knob you are not
    // holding, which is the point of it.
    //
    // The delta is zeroed once used, or the `ScrollArea` around the columns takes it
    // as well and the whole panel slides while the knob turns.
    // `enabled` has to gate these by hand: the response was taken when the cell was
    // allocated, which is before the caller's `ui.disable()`, so a disabled dial would
    // still report a drag and move.
    let wheel = if look.enabled && response.hovered() {
        ui.ctx().input_mut(|i| {
            let d = i.smooth_scroll_delta.y;
            if d != 0.0 {
                i.smooth_scroll_delta.y = 0.0;
            }
            d
        })
    } else {
        0.0
    };

    if !look.enabled {
        // Nothing to apply.
    } else if wheel != 0.0 {
        let fine = ui.input(|i| i.modifiers.shift_only());
        let travel = if fine { FINE_WHEEL } else { COARSE_WHEEL };
        let at = turned(wheel, travel);
        // A wheel notch is a complete gesture rather than the middle of one: the
        // host gets a begin and an end around each, which is what makes it record
        // as a value change instead of as a drag that never finishes.
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, at);
        setter.end_set_parameter(param);
    } else if response.double_clicked() || (response.clicked() && ui.input(|i| i.modifiers.command))
    {
        // A marked dial resets to its mark, not its default: a voice pan defaults to one
        // side, and the gesture is reached for to put it back in the middle.
        let home = match origin {
            ArcOrigin::Marked(at) => at,
            _ => param.default_normalized_value(),
        };
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, home);
        setter.end_set_parameter(param);
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
    } else if response.dragged() {
        // Vertical and inverted: up is more, which is what a physical knob does
        // under a finger even though it is rotating.
        let fine = ui.input(|i| i.modifiers.shift_only());
        let travel = if fine { FINE_DRAG } else { COARSE_DRAG };
        let at = turned(-response.drag_delta().y, travel);
        setter.set_parameter_normalized(param, at);
    } else if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    // The parameter as it now stands, snapped, and not where the turn has got to: a
    // stepped knob points at the step it is on.
    let shown = param.modulated_normalized_value();
    let steps = step_centres(ui, response.id, param);
    paint_knob(ui, rect, shown, origin, &response, look.track, &steps);
    explain(response, param.name());
}

/// How much room a quad's four dials are given.
///
/// The question the swatch exists to answer, so both answers are drawable rather than one
/// being chosen here by eye.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum QuadFit {
    /// Exactly one knob cell. The block gives up what the lift gives a single dial, since
    /// four small arcs do not leave one empty triangle under them, so the cell comes to
    /// [`KNOB_CELL_HEIGHT`] and the editor's height model is untouched.
    Tight,
    /// The dial's own diameter, which costs the cell what a knob's scale is lifted by.
    Roomy,
}

impl QuadFit {
    /// How far across the block of four is.
    pub(crate) const fn block(self) -> f32 {
        match self {
            QuadFit::Tight => KNOB_DIAMETER - END_LIFT,
            QuadFit::Roomy => KNOB_DIAMETER,
        }
    }

    /// One of the four dials.
    pub(crate) const fn diameter(self) -> f32 {
        (self.block() - QUAD_GAP) * 0.5
    }

    /// What the cell comes to, which is a knob's cell for [`QuadFit::Tight`].
    pub(crate) const fn height(self) -> f32 {
        KNOB_CELL_HEIGHT - (KNOB_DIAMETER - self.block()) + END_LIFT
    }
}

/// One dial of a quad: what the readout calls it, the voice that lights it, and what it
/// turns.
pub(crate) struct QuadDial<'a, P: DialParam> {
    pub(crate) name: &'a str,
    pub(crate) tint: theme::Tint,
    pub(crate) param: &'a P,
    /// A dial that is greyed out and will not move, for a voice nothing is reading.
    pub(crate) enabled: bool,
}

/// Four dials in one cell, each lit by its own voice.
///
/// Four taps in the width of one knob. What a cell holds once is shared: the name under
/// the block, the scale, and a single readout. What is per dial is the arc and its colour,
/// which is the association a tint already carries, so a quad under "Level" says four
/// levels and which tap each belongs to.
///
/// The scale is drawn **once, from the first parameter**, and only where all four agree on
/// their ends: four taps' levels are one range, where a row of sends and a row of times
/// would not be. Where they disagree the space is taken and nothing is drawn, which is
/// what [`ends_row`] already does for a parameter whose two ends format alike.
///
/// The readout names the dial it reports, because at rest it has to report one of four and
/// a bare figure under a cell called "Level" does not say whose. Which dial that is
/// follows the pointer and outlives it: the last one crossed is held in egui memory, keyed
/// as an entry buffer is, by the scope and the cell's own name.
///
/// A dial whose voice is not being read is drawn dead, as [`knob_enabled`] draws a whole
/// cell: the gestures are gated and the arc is faded, and the readout still reports it, so
/// a silent tap's settings can be read without being turned.
///
/// There is no corner switch. It lifts into the margin beside a dial that fills its cell,
/// and four dials leave no such margin.
///
/// Fewer than four leave their places empty rather than growing the dials, so a box of
/// three oscillators reads in the same positions as a box of four.
pub(crate) fn quad<P: DialParam>(
    ui: &mut egui::Ui,
    label: &str,
    dials: &[QuadDial<'_, P>],
    setter: &ParamSetter,
    fit: QuadFit,
) {
    debug_assert!(
        (1..=4).contains(&dials.len()),
        "a quad holds one to four dials"
    );
    let size = egui::vec2(KNOB_WIDTH, fit.height());
    let layout = egui::Layout::top_down(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.set_min_width(KNOB_WIDTH);
        ui.set_max_width(KNOB_WIDTH);

        let block = fit.block();
        let (rect, response) =
            ui.allocate_exact_size(egui::Vec2::splat(block), egui::Sense::hover());
        // Centred in the cell, as a single dial is, so a quad stands in a row of knobs.
        let rect = egui::Rect::from_center_size(
            egui::pos2(ui.min_rect().center().x, rect.center().y),
            rect.size(),
        );

        let shown = shown_dial(ui, response.id, label).min(dials.len() - 1);
        let diameter = fit.diameter();
        let step = diameter + QUAD_GAP;
        for (i, d) in dials.iter().enumerate() {
            let at = rect.left_top() + egui::vec2((i % 2) as f32 * step, (i / 2) as f32 * step);
            let small = egui::Rect::from_min_size(at, egui::Vec2::splat(diameter));
            // `interact` rather than another allocation: the block above is what the cell
            // paid for, and four allocations inside it would be four more.
            let hit = ui.interact(small, response.id.with(i), egui::Sense::click_and_drag());
            if hit.hovered() {
                ui.memory_mut(|m| m.data.insert_temp(hover_id(response.id, label), i));
            }
            // A child rather than `ui.disable()`, which would take the dials after this
            // one with it, and rather than `ui.scope`, which allocates what the child used
            // and would stand the cell four item spacings off the height model.
            // `new_child` allocates nothing in the parent, and disabling it fades the
            // painter, which is how a whole cell is greyed.
            let mut builder = egui::UiBuilder::new().max_rect(small);
            if !d.enabled {
                builder = builder.disabled();
            }
            let mut lit = ui.new_child(builder);
            theme::tinted(&mut lit, d.tint, |ui| {
                let look = DialLook {
                    track: QUAD_TRACK,
                    enabled: d.enabled,
                    origin: None,
                };
                dial(ui, small, hit, look, d.param, setter);
            });
        }

        // No lift: the gap under a small arc is a fraction of what a knob's leaves, and
        // two arcs side by side leave two gaps rather than one space to sit in.
        let lo = dials[0].param.normalized_value_to_string(0.0, false);
        let hi = dials[0].param.normalized_value_to_string(1.0, false);
        let agree = dials.iter().all(|d| {
            d.param.normalized_value_to_string(0.0, false) == lo
                && d.param.normalized_value_to_string(1.0, false) == hi
        });
        if agree {
            ends_row(ui, trim_end(&lo), trim_end(&hi), 0.0);
        } else {
            ui.add_space(END_HEIGHT);
        }

        ui.add_sized(
            [KNOB_WIDTH, KNOB_TEXT_HEIGHT],
            egui::Label::new(secondary(ui, label)).truncate(),
        );
        let d = &dials[shown];
        knob_value(ui, d.param, setter, Some(d.name));
    });
}

/// Which of a quad's four dials the readout is speaking for.
///
/// The one the pointer last crossed, and the first until it has crossed any: a readout
/// that emptied when the pointer left would be blank most of the time, and one that kept
/// no memory would jump back to the same dial after every pass across the cell.
/// One control of four voices in one quad, each dial tinted as its voice and named by its
/// number. `levels`, given for every control but the level itself, draws a silent voice's
/// dial dead and still read, since a level is how a voice is brought in and so always turns.
/// The Voicing's rows and the Lab's late voices, drawn alike.
pub(crate) fn voice_quad(
    ui: &mut egui::Ui,
    label: &str,
    params: [&FloatParam; 4],
    levels: Option<[&FloatParam; 4]>,
    setter: &ParamSetter,
) {
    const NAMES: [&str; 4] = ["1", "2", "3", "4"];
    let dials: [QuadDial<'_, FloatParam>; 4] = std::array::from_fn(|i| QuadDial {
        name: NAMES[i],
        tint: theme::Tint::voice(i),
        param: params[i],
        enabled: levels.is_none_or(|l| l[i].value() > 0.0),
    });
    quad(ui, label, &dials, setter, QuadFit::Roomy);
}

fn shown_dial(ui: &egui::Ui, scope: egui::Id, label: &str) -> usize {
    ui.memory(|m| m.data.get_temp(hover_id(scope, label)))
        .unwrap_or(0usize)
}

/// Where a quad remembers which dial it is reporting.
///
/// The cell's own name as well as the scope, for the reason [`entry_id`] gives: two quads
/// drawn in one row would otherwise be one widget as far as memory is concerned.
fn hover_id(scope: egui::Id, label: &str) -> egui::Id {
    scope.with(("quad-shown", label))
}

/// The two end values, under the knob and flanking it.
///
/// Formatted through the parameter's own `normalized_value_to_string` at 0 and 1 rather
/// than read off a `FloatRange`, which is what makes a dynamic end work: the delay times
/// are a plain 0..1 parameter whose formatter runs the value through `DelayRange`, so
/// these follow the Range drop-down from Flange's 0.1-20 to Long's 100-2000 without
/// knowing that any of that exists. A parameter whose range really is fixed gets the
/// fixed numbers from the same call.
///
/// The unit is left off. It is on the value readout directly below, and twice in a
/// 72-point column is noise rather than information.
fn knob_ends<P: DialParam>(ui: &mut egui::Ui, param: &P, lift: f32) {
    let lo = param.normalized_value_to_string(0.0, false);
    let hi = param.normalized_value_to_string(1.0, false);
    ends_row(ui, trim_end(&lo), trim_end(&hi), lift);
}

/// A scale's two numbers, flanking whatever sits above them.
///
/// `lift` raises them into the dial's own lower corners, which the arc's gap leaves empty,
/// and is the caller's because a quad's four small arcs do not leave the same gap a single
/// dial does. It is shared with the height model, which has to agree.
fn ends_row(ui: &mut egui::Ui, lo: &str, hi: &str, lift: f32) {
    ui.add_space(-lift);
    // A parameter whose ends format the same way has nothing to say here. Freeze and the
    // mutes are the obvious case, but a percentage rounded to no decimals can do it too.
    // The space is still taken, so a row of knobs keeps one baseline.
    if lo == hi {
        ui.add_space(END_HEIGHT);
        return;
    }
    // Each label **centred in its own half**, rather than flush with the half's outer
    // edge. Flush looks right only while both strings are the same length: "0" against
    // "100" puts one glyph far left and three far right, and the pair reads as off to one
    // side of its knob. Centred, the anchor is the same two points whatever the strings
    // are, and those land within a point of where the arc ends.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let half = egui::vec2(KNOB_WIDTH * 0.5, END_HEIGHT);
        let centred = egui::Layout::top_down(egui::Align::Center);
        for text in [lo, hi] {
            ui.allocate_ui_with_layout(half, centred, |ui| {
                ui.label(tertiary(ui, text));
            });
        }
    });
}

/// A scale's number without its trailing decimal.
///
/// `100.0` and `0.0` on a scale are two characters of precision nobody asked for; the
/// readout under a dial keeps its decimal, that one being a value rather than a bound.
fn trim_end(text: &str) -> &str {
    text.strip_suffix(".0").unwrap_or(text)
}

/// One nudge of a knob, as a normalized position.
///
/// Shared by the wheel and the drag so the two cannot drift apart, and a free function so
/// the clamping is testable: a knob that runs past its own ends feeds the host a value
/// outside 0..1, which it will clamp silently and differently from how the editor drew
/// it.
fn knob_step(normalized: f32, delta: f32, travel: f32) -> f32 {
    (normalized + delta / travel).clamp(0.0, 1.0)
}

/// Where a knob's turn has got to, and the value its parameter snapped to from there.
///
/// Kept in egui memory between frames, because a stepped parameter reads back as its
/// step: a turn that restarted from the parameter each frame lost every movement short
/// of half a step, so a slow drag across six choices never left the first. The note
/// divisions passed only because their steps are smaller, and a fine drag stuck on them
/// too.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    at: f32,
    snapped: f32,
}

/// One frame of a turn: on from where the last one got to, so long as the parameter is
/// still where that left it. Moved by anything else, an automation lane, a preset or a
/// reset, the turn starts again from the parameter.
fn turn(last: Option<Turn>, now: f32, delta: f32, travel: f32, snap: impl Fn(f32) -> f32) -> Turn {
    let from = match last {
        Some(t) if (t.snapped - now).abs() < 1e-6 => t.at,
        _ => now,
    };
    let at = knob_step(from, delta, travel);
    Turn {
        at,
        snapped: snap(at),
    }
}

/// The least distance along the track between two step marks, in points. Closer than
/// this they read as a ring and not as stops, and are left out.
const MIN_TICK_GAP: f32 = 4.0;

/// More stops than this and a parameter is drawn as continuous whatever its step.
const MOST_STEPS: usize = 64;

/// Where a stepped parameter's steps sit along the travel, and nothing for a continuous one.
///
/// Read off the parameter's own snapping rather than its type, so an enum, an integer and
/// a float with a step size are all found, skewed ranges included. Once per knob: kept in
/// egui memory under the parameter's name as well as the knob's id, because a switched
/// cell shows two parameters in one place.
fn step_centres<P: Param>(ui: &egui::Ui, id: egui::Id, param: &P) -> std::sync::Arc<[f32]> {
    let id = id.with(("steps", param.name()));
    if let Some(steps) = ui.ctx().data(|d| d.get_temp::<std::sync::Arc<[f32]>>(id)) {
        return steps;
    }
    let steps: std::sync::Arc<[f32]> =
        steps_of(|n| param.preview_normalized(param.preview_plain(n))).into();
    ui.ctx().data_mut(|d| d.insert_temp(id, steps.clone()));
    steps
}

/// Every distinct value `snap` lands on across the travel, in order, or nothing if there
/// are more than [`MOST_STEPS`] of them.
fn steps_of(snap: impl Fn(f32) -> f32) -> Vec<f32> {
    const PROBES: usize = 1024;
    let mut steps: Vec<f32> = Vec::new();
    for i in 0..=PROBES {
        let v = snap(i as f32 / PROBES as f32);
        if steps.last().is_none_or(|last| (v - last).abs() > 1e-6) {
            if steps.len() == MOST_STEPS {
                return Vec::new();
            }
            steps.push(v);
        }
    }
    steps
}

/// Where one knob's entry buffer lives in egui memory.
///
/// The scope id alone is not enough: sibling knobs drawn in one row can land on the same
/// one, and then every readout in the row shares a buffer, so clicking one puts a panel of
/// cents and milliseconds and bipolar pans all into entry reading "100 %" together. The
/// parameter's own name is what makes it one knob's, a panel being unable to hold two
/// parameters of one name even where the labels repeat ("V1" sits under Detune, Delay,
/// Level and Pan).
fn entry_id(scope: egui::Id, name: &str) -> egui::Id {
    scope.with(("entry", name))
}

/// The knob's value, as a label that becomes a text field when clicked.
///
/// Separate from `knob` because the entry state machine is the whole of it: the buffer has
/// to survive between frames, be addressed only by this widget, and be abandoned on
/// Escape without writing anything.
fn knob_value<P: DialParam>(
    ui: &mut egui::Ui,
    param: &P,
    setter: &ParamSetter,
    names: Option<&str>,
) {
    let id = entry_id(ui.scope_id(), param.name());
    let editing: Option<String> = ui.memory(|m| m.data.get_temp(id));

    match editing {
        Some(mut text) => {
            let edit = ui.add_sized(
                [KNOB_PILL_WIDTH, KNOB_TEXT_HEIGHT],
                egui::TextEdit::singleline(&mut text)
                    .font(egui::TextStyle::Monospace)
                    .align(egui::Align2::CENTER_CENTER),
            );
            edit.request_focus();

            if ui.input(|i| i.key_pressed(egui::Key::Escape)) || edit.lost_focus() {
                let committed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if committed {
                    if let Some(v) = param.string_to_normalized_value(&text) {
                        setter.begin_set_parameter(param);
                        setter.set_parameter_normalized(param, v);
                        setter.end_set_parameter(param);
                    }
                }
                ui.memory_mut(|m| m.data.remove::<String>(id));
            } else {
                ui.memory_mut(|m| m.data.insert_temp(id, text));
            }
        }
        None => {
            let shown = param.normalized_value_to_string(param.modulated_normalized_value(), true);
            // A quad's readout speaks for whichever of its four dials the pointer last
            // crossed, so it says which one. A knob's speaks for the dial above it and
            // has nothing to add.
            let shown = match names {
                Some(name) => format!("{name} {shown}"),
                None => shown,
            };
            // Truncated rather than wrapped. A value that wraps makes its cell taller
            // than the others in the row, and the whole row of knobs stops lining up:
            // the offsets read "0.0 % of time", which is two lines at this width.
            let label = ui.add_sized(
                [KNOB_PILL_WIDTH, KNOB_TEXT_HEIGHT],
                egui::Button::new(secondary(ui, &shown)).truncate(),
            );
            if label.clicked() {
                let typed =
                    param.normalized_value_to_string(param.modulated_normalized_value(), true);
                ui.memory_mut(|m| m.data.insert_temp(id, typed));
            }
        }
    }
}

/// Clearspace, a track, a filled arc and a pointer.
///
/// The gap at the bottom is deliberate and is what makes a knob readable at a glance:
/// with a full circle there is no "off", and the eye has nothing to measure the pointer
/// against. `KNOB_GAP_TURNS` is the fraction of a turn left open.
///
/// `origin` is where the arc grows from, and whether that point is marked: see
/// [`ArcOrigin`].
fn paint_knob(
    ui: &egui::Ui,
    rect: egui::Rect,
    normalized: f32,
    origin_at: ArcOrigin,
    response: &egui::Response,
    track: f32,
    steps: &[f32],
) {
    use std::f32::consts::TAU;

    let painter = ui.painter_at(rect.expand(3.0));
    let visuals = ui.style().interact(response);
    let centre = rect.center();
    let radius = rect.width() * 0.5 - 2.0;

    // Straight down is TAU/4 in egui's y-down coordinates; the sweep is symmetric
    // about straight up.
    let sweep = TAU * (1.0 - KNOB_GAP_TURNS);
    let start = TAU * 0.25 + (TAU - sweep) * 0.5;

    let arc = |from: f32, to: f32, width: f32, at: f32, colour: egui::Color32| {
        let steps = 48;
        let points: Vec<egui::Pos2> = (0..=steps)
            .map(|i| {
                let a = from + (to - from) * i as f32 / steps as f32;
                centre + egui::vec2(a.cos(), a.sin()) * at
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(width, colour)));
    };

    // A stepped control marks the centre of every step just outside the track, so the
    // stops can be seen before the knob is turned. Only where they stay apart: Voicing's
    // forty-nine semitones on a quad would be a solid ring rather than marks.
    if steps.len() > 1 && sweep * radius / (steps.len() - 1) as f32 >= MIN_TICK_GAP {
        let colour = visuals.fg_stroke.color.gamma_multiply(0.6);
        let (inner, outer) = (radius + track * 0.5 + 0.5, radius + track * 0.5 + 2.5);
        for &at in steps {
            let a = start + sweep * at;
            let out = egui::vec2(a.cos(), a.sin());
            painter.line_segment(
                [centre + out * inner, centre + out * outer],
                egui::Stroke::new(1.0, colour),
            );
        }
    }
    let filled = normalized.clamp(0.0, 1.0);
    let end = start + sweep * filled;
    let from = origin_at.from();
    let origin = start + sweep * from;
    arc(
        start,
        start + sweep,
        track,
        radius,
        ui.visuals().widgets.inactive.bg_fill,
    );
    // Not at the origin. A polyline whose points are all the same has zero-length segments,
    // and epaint takes a normal from each one: the normals come out NaN and the shape
    // rasterises as a filled square over the whole knob. Every knob at its minimum was
    // a black box until this guard went in.
    if (filled - from).abs() > 1e-4 {
        // One band per voice the control moves, side by side across the track's own
        // thickness, so a knob that moves the left line and the right says which two
        // rather than only that it moves more than one. `theme.rs` has the argument.
        let tint = theme::current();
        let bands = tint.as_ref().map_or(1, |t| t.bands().len());
        let width = track / bands as f32;
        for band in 0..bands {
            // The one colour here that is not already a widget visual, so it is the one
            // that has to be greyed by hand: `interact` hands back the disabled set for
            // everything else, and an accent arc at full strength over a greyed dial
            // reads as enabled.
            let colour = tint
                .as_ref()
                .map_or_else(|| ui.visuals().selection.bg_fill, |t| t.bands()[band]);
            let colour = if ui.is_enabled() {
                colour
            } else {
                ui.visuals().gray_out(colour)
            };
            // Outermost band first, each one sitting inside the last.
            let at = radius + track * 0.5 - width * (band as f32 + 0.5);
            arc(origin, end, width, at, colour);
        }
    }

    // Over the arc, so the tick is there whichever way the arc leaves it.
    if matches!(origin_at, ArcOrigin::Marked(_)) {
        let out = egui::vec2(origin.cos(), origin.sin());
        painter.line_segment(
            [
                centre + out * (radius - track * 0.5),
                centre + out * (radius + track * 0.5 + 1.0),
            ],
            egui::Stroke::new(1.5, visuals.fg_stroke.color),
        );
    }

    // The pointer stops short of the track so the two do not merge into a blob at the
    // small end of the size range.
    let tip = centre + egui::vec2(end.cos(), end.sin()) * (radius - track);
    painter.line_segment(
        [centre + (tip - centre) * 0.35, tip],
        egui::Stroke::new(2.0, visuals.fg_stroke.color),
    );
}

/// A caption over a run of knobs that share a target, so the target is named once.
///
/// It saves height rather than costing it, which is not obvious: a group wraps whole, so
/// three pairs fit two per row where six loose knobs wrapped four and two. `README.md` has
/// the case that asks for it.
///
/// `wide` is the group's width in knobs, stated rather than measured because
/// `horizontal_wrapped` has to know how much room the group needs before its contents are
/// drawn, which is also why `knob` allocates an exact cell.
pub(crate) fn group(ui: &mut egui::Ui, title: &str, wide: usize, body: impl FnOnce(&mut egui::Ui)) {
    let width = cell_width(wide);
    let cell = egui::vec2(width, KNOB_CELL_HEIGHT + GROUP_CAPTION_HEIGHT);
    ui.allocate_ui_with_layout(cell, egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_sized(
            [width, GROUP_CAPTION_HEIGHT],
            egui::Label::new(secondary(ui, title)).truncate(),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = ROW_SPACING;
            body(ui);
        });
    });
}

/// A run of cells as tall as a [`group`] and with no caption, to stand level beside one.
///
/// A centred row puts a shorter cell's readout half a caption above the group's, and a
/// bottom-aligned egui row drifts down a little with every cell it places.
pub(crate) fn uncaptioned(ui: &mut egui::Ui, wide: usize, body: impl FnOnce(&mut egui::Ui)) {
    group(ui, "", wide, body);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A knob cannot be driven past its own ends.
    ///
    /// Both the wheel and the drag go through `knob_step`, so this covers both. The
    /// clamp matters beyond tidiness: a normalized value outside 0..1 is clamped by the
    /// host, silently, and not necessarily where the editor drew the pointer.
    #[test]
    fn a_knob_stops_at_both_ends_however_hard_it_is_pushed() {
        for travel in [COARSE_DRAG, FINE_DRAG, COARSE_WHEEL] {
            assert_eq!(knob_step(1.0, 10.0 * travel, travel), 1.0);
            assert_eq!(knob_step(0.0, -10.0 * travel, travel), 0.0);
            // Half the travel moves half the range, which is the claim the constants
            // are named for.
            let half = knob_step(0.0, travel * 0.5, travel);
            assert!((half - 0.5).abs() < 1e-6, "half the travel moved to {half}");
        }
        // Fine is slower than coarse, in both gestures. If these ever swap, shift-drag
        // becomes the fast one and nothing else notices. A const block, so this is the
        // compiler rather than the test suite: the constants are known at compile time
        // and there is no reason to wait for a run to hear about it.
        const {
            assert!(FINE_DRAG > COARSE_DRAG);
            assert!(FINE_WHEEL > COARSE_WHEEL);
        }
    }

    /// A slow turn across a stepped control adds up to the next step.
    ///
    /// Six steps, as the Cascade's Interval had, turned a pixel a frame for a third of
    /// the travel, which in no one frame comes near half a step. Before `Turn` the turn
    /// restarted from the snapped parameter every frame and never left the first step.
    #[test]
    fn a_slow_turn_across_steps_adds_up() {
        let p = FloatParam::new("Steps", 0.0, FloatRange::Linear { min: 0.0, max: 5.0 })
            .with_step_size(1.0);
        let snap = |n: f32| p.preview_normalized(p.preview_plain(n));
        let frames = (COARSE_DRAG / 3.0) as usize;

        let (mut last, mut now) = (None, p.unmodulated_normalized_value());
        for _ in 0..frames {
            let t = turn(last, now, 1.0, COARSE_DRAG, snap);
            // The parameter takes the step the turn has reached.
            now = t.snapped;
            last = Some(t);
        }
        assert_eq!(
            p.preview_plain(now),
            2.0,
            "a third of the travel is two steps"
        );

        // What it was: a turn read back from the parameter every frame.
        let mut stuck = p.unmodulated_normalized_value();
        for _ in 0..frames {
            stuck = snap(knob_step(stuck, 1.0, COARSE_DRAG));
        }
        assert_eq!(p.preview_plain(stuck), 0.0);
    }

    /// A parameter moved by anything else starts the turn again from where it now is.
    #[test]
    fn a_turn_starts_again_from_a_parameter_moved_elsewhere() {
        let snap = |n: f32| (n * 5.0).round() / 5.0;
        let t = Turn {
            at: 0.55,
            snapped: 0.6,
        };
        assert_eq!(turn(Some(t), 0.6, 0.0, COARSE_DRAG, snap).at, 0.55);
        assert_eq!(turn(Some(t), 0.2, 0.0, COARSE_DRAG, snap).at, 0.2);
        assert_eq!(turn(None, 0.2, 0.0, COARSE_DRAG, snap).at, 0.2);
    }

    /// Where a double-click on a knob sends its parameter.
    fn reset(param: &FloatParam) -> f32 {
        use crate::headless::OfflineGui;
        use nice_plug::context::gui::GuiContext;
        use std::sync::atomic::Ordering;

        let host = std::sync::Arc::new(OfflineGui::default());
        let gui = GuiContext::new(host.clone());
        let ctx = egui::Context::default();
        let at = egui::pos2(100.0, 50.0);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let clicks = [
            vec![egui::Event::PointerMoved(at)],
            vec![press(true), press(false)],
            vec![press(true), press(false)],
        ];
        for (i, events) in clicks.into_iter().enumerate() {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(200.0, 200.0),
                )),
                time: Some(i as f64 * 0.05),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(KNOB_DIAMETER));
                let response = ui.interact(
                    rect,
                    egui::Id::NULL.with("dial"),
                    egui::Sense::click_and_drag(),
                );
                let look = DialLook {
                    track: KNOB_TRACK,
                    enabled: true,
                    origin: None,
                };
                dial(ui, rect, response, look, param, &gui.param_setter());
            });
            out.textures_delta.clear();
        }
        assert_eq!(
            host.ends.load(Ordering::Relaxed),
            1,
            "the double-click did not reset once"
        );
        f32::from_bits(host.last.load(Ordering::Relaxed))
    }

    /// A signed dial resets to its centre tick and any other to its default.
    ///
    /// A voice pan defaults to one side, so a reset to the default put it back hard over
    /// when the gesture was reached for to centre it.
    #[test]
    fn a_reset_returns_a_signed_dial_to_its_tick_and_any_other_to_its_default() {
        let pan = FloatParam::new(
            "Pan",
            -1.0,
            FloatRange::Linear {
                min: -1.0,
                max: 1.0,
            },
        );
        assert_eq!(
            pan.preview_plain(reset(&pan)),
            0.0,
            "a pan reset off centre"
        );

        let makeup = FloatParam::new(
            "Makeup",
            6.0,
            FloatRange::Linear {
                min: -12.0,
                max: 24.0,
            },
        );
        assert_eq!(
            makeup.preview_plain(reset(&makeup)),
            0.0,
            "makeup reset off its zero"
        );

        let mix = FloatParam::new("Mix", 0.3, FloatRange::Linear { min: 0.0, max: 1.0 });
        assert_eq!(
            mix.preview_plain(reset(&mix)),
            0.3,
            "an unsigned dial left its default"
        );
    }

    /// A stepped parameter's marks are its steps, and a continuous one has none.
    #[test]
    fn a_stepped_knob_is_marked_at_each_step_and_a_continuous_one_is_not() {
        let six = FloatParam::new("Six", 0.0, FloatRange::Linear { min: 0.0, max: 5.0 })
            .with_step_size(1.0);
        let steps = steps_of(|n| six.preview_normalized(six.preview_plain(n)));
        let want: Vec<f32> = (0..6).map(|k| k as f32 / 5.0).collect();
        assert_eq!(steps.len(), 6, "{steps:?}");
        for (got, want) in steps.iter().zip(&want) {
            assert!((got - want).abs() < 1e-6, "{steps:?}");
        }

        let divisions = EnumParam::new("Division", crate::units::TempoDivision::Eighth);
        let n = crate::units::TempoDivision::variants().len();
        assert_eq!(
            steps_of(|v| divisions.preview_normalized(divisions.preview_plain(v))).len(),
            n
        );

        let smooth = FloatParam::new("Smooth", 0.5, FloatRange::Linear { min: 0.0, max: 1.0 });
        assert!(steps_of(|n| smooth.preview_normalized(smooth.preview_plain(n))).is_empty());
        // A step so fine it is a continuous control in all but name.
        let fine = FloatParam::new(
            "Fine",
            0.0,
            FloatRange::Linear {
                min: -60.0,
                max: 0.0,
            },
        )
        .with_step_size(0.1);
        assert!(steps_of(|n| fine.preview_normalized(fine.preview_plain(n))).is_empty());
    }

    /// The lift is the arc's own geometry, not a number that looked right.
    ///
    /// `END_LIFT` is written out because the height model is a `const fn`, so nothing in
    /// the build connects it to the shape it describes. This does: change the gap or the
    /// dial's size and the scale moves, so the constant has to move with them, and if it
    /// does not, the height model is quietly wrong about every knob row in the editor.
    #[test]
    fn the_lift_is_the_arc_s_own_geometry() {
        use std::f32::consts::TAU;
        let radius = KNOB_DIAMETER * 0.5 - 2.0;
        // Each end of the arc sits half the gap either side of straight down; this is how
        // far it is above the dial's lowest point.
        let from_geometry = KNOB_DIAMETER * 0.5 - radius * (TAU * KNOB_GAP_TURNS * 0.5).cos();
        assert!(
            (END_LIFT - from_geometry).abs() < 0.05,
            "END_LIFT is {END_LIFT} where the arc puts it at {from_geometry}"
        );
        // And the labels stay inside the dial: a lift past the arc's end would put the
        // scale over the stroke rather than in the gap under it.
        const { assert!(END_LIFT > 0.0 && END_LIFT < KNOB_DIAMETER * 0.5) };
    }
}

#[cfg(test)]
mod arc_tests {
    use super::*;
    use crate::headless::frame_with;
    use nice_plug::params::InternalParamMut;

    /// How far the lit arc reaches either side of the dial's centre, or `None` for no arc.
    fn lit(param: &FloatParam, value: f32) -> Option<(f32, f32)> {
        reach(param, value, KnobCell::named("Dial"))
    }

    /// The same, for a dial whose arc grows from the high end.
    fn lit_from_top(param: &FloatParam, value: f32) -> Option<(f32, f32)> {
        reach(param, value, KnobCell::named("Dial").lit_from_top())
    }

    fn reach(param: &FloatParam, value: f32, spec: KnobCell<'_>) -> Option<(f32, f32)> {
        // SAFETY: there is no host here and nothing is listening.
        unsafe {
            param._internal_set_plain_value(value);
        }
        let tint = theme::Tint::voice(0);
        let colour = tint.lead();
        let mut middle = 0.0;
        let (ctx, out, _) = frame_with((200.0, 200.0), |ui, setter| {
            middle = ui.cursor().left() + KNOB_WIDTH * 0.5;
            theme::tinted(ui, tint, |ui| knob_cell(ui, param, setter, spec));
        });
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        let mut textures = out.textures_delta;
        textures.clear();

        let mut reach: Option<(f32, f32)> = None;
        for clipped in &primitives {
            let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };
            for v in mesh.vertices.iter().filter(|v| v.color == colour) {
                let x = v.pos.x - middle;
                let (lo, hi) = reach.unwrap_or((x, x));
                reach = Some((lo.min(x), hi.max(x)));
            }
        }
        reach
    }

    fn dial_over(min: f32, max: f32) -> FloatParam {
        FloatParam::new("Dial", max, FloatRange::Linear { min, max })
    }

    /// A signed dial's arc is on the side its value is, and absent at zero.
    #[test]
    fn a_signed_dial_is_lit_from_zero_toward_its_value() {
        let pan = dial_over(-1.0, 1.0);
        assert_eq!(lit(&pan, 0.0), None, "a centred pan is lit");

        // The stroke has square ends, which straddle the origin by less than a point.
        let (lo, hi) = lit(&pan, -0.5).expect("a pan to the left is not lit");
        assert!(lo < -10.0 && hi < 1.0, "left reached {lo} to {hi}");
        let (lo, hi) = lit(&pan, 0.5).expect("a pan to the right is not lit");
        assert!(lo > -1.0 && hi > 10.0, "right reached {lo} to {hi}");
    }

    /// The origin is zero itself, not the middle of the travel.
    #[test]
    fn a_lopsided_dial_is_lit_from_its_own_zero() {
        let makeup = dial_over(-12.0, 24.0);
        assert_eq!(lit(&makeup, 0.0), None, "no makeup is lit");
        // The middle of this travel is well over zero, so it is lit, and to the left.
        let (lo, _) = lit(&makeup, 6.0).expect("6 dB of makeup is not lit");
        assert!(lo < -10.0, "the arc starts at {lo}");
    }

    /// A gain read in decibels is lit from 0 dB, though its plain value is never negative.
    #[test]
    fn a_gain_is_lit_from_unity() {
        use nice_plug::util::db_to_gain;
        let gain = crate::params::output_gain_param("Out Gain");
        assert_eq!(lit(&gain, 1.0), None, "a gain at 0 dB is lit");
        // 0 dB is well right of the top of this dial, so a boost stays on that side.
        let (lo, _) = lit(&gain, db_to_gain(12.0)).expect("a boost is not lit");
        assert!(lo > 5.0, "a boost reached back to {lo}");
        let (lo, hi) = lit(&gain, db_to_gain(-36.0)).expect("a full cut is not lit");
        assert!(lo < -20.0 && hi > 5.0, "a full cut reached {lo} to {hi}");
    }

    /// The reversed dial is the low one's mirror: dark at the top, full at the bottom.
    ///
    /// Not a cosmetic flag. An upper bound lit from the low end draws the band it keeps
    /// while the lower bound beside it draws the band it drops, so the pair would read as
    /// two different quantities. `from_top` is what makes both read as what was taken.
    #[test]
    fn a_dial_lit_from_the_top_is_dark_at_its_maximum() {
        let bound = dial_over(40.0, 16000.0);
        assert_eq!(
            lit_from_top(&bound, 16000.0),
            None,
            "a wide-open bound is lit"
        );
        assert_eq!(
            lit(&bound, 40.0),
            None,
            "the unreversed dial disagrees at its floor"
        );

        // Closed right down, so the arc is the whole sweep either way round.
        let (lo, hi) = lit_from_top(&bound, 40.0).expect("a closed bound is not lit");
        assert!(
            lo < -20.0 && hi > 20.0,
            "a closed bound reached {lo} to {hi}"
        );
        let (was_lo, was_hi) = lit(&bound, 16000.0).expect("a full dial is not lit");
        assert!(
            (lo - was_lo).abs() < 1.0 && (hi - was_hi).abs() < 1.0,
            "a full sweep reached {lo} to {hi} reversed and {was_lo} to {was_hi} not"
        );
    }

    /// A range that only touches zero grows from its low end.
    #[test]
    fn an_unsigned_dial_is_lit_from_its_low_end() {
        for (min, max) in [(0.0, 1.0), (-60.0, 0.0)] {
            let dial = dial_over(min, max);
            assert_eq!(lit(&dial, min), None, "{min}..{max} is lit at its low end");
            let (lo, hi) = lit(&dial, max).expect("a dial at its top is not lit");
            assert!(lo < -20.0 && hi > 20.0, "{min}..{max} reached {lo} to {hi}");
        }
    }
}

#[cfg(test)]
mod quad_tests {
    use super::*;
    use crate::headless::frame_with;

    /// A tight quad stands in a row of knobs without changing what a row costs.
    ///
    /// Measured from a frame rather than asserted from the constants: the whole claim is
    /// about what egui lays out, and a model of a layout is only cheaper than the layout
    /// where the layout cannot surprise you. Break the block's size and the height moves
    /// off the cell, which is the editor's height model quietly wrong about every row the
    /// widget is used in.
    #[test]
    fn a_tight_quad_is_exactly_one_knob_cell() {
        let p = crate::front::phaser::PhaserParams::default();
        let drawn_of = |count: usize, fit: QuadFit, live: usize| {
            let dials: Vec<QuadDial<'_, FloatParam>> = (0..count)
                .map(|i| QuadDial {
                    name: ["A", "B", "C", "D"][i],
                    tint: theme::Tint::voice(i),
                    param: &p.depth,
                    enabled: i < live,
                })
                .collect();
            let (_, out, size) = frame_with((400.0, 400.0), |ui, setter| {
                quad(ui, "Level", &dials, setter, fit);
            });
            let mut textures = out.textures_delta;
            textures.clear();
            size
        };
        let drawn = |fit: QuadFit, live: usize| drawn_of(4, fit, live);

        // Against a knob drawn through the same harness, not against the constant: what
        // is claimed is that the two cells are the same, and a figure of their own tells
        // the two apart from whatever a bare frame adds to both.
        let (_, out, cell) = frame_with((400.0, 400.0), |ui, setter| {
            knob(ui, "Level", &p.depth, setter);
        });
        let mut textures = out.textures_delta;
        textures.clear();

        let tight = drawn(QuadFit::Tight, 4);
        assert!(
            (tight.x - cell.x).abs() < 1.0,
            "a quad came to {} points wide against a knob cell's {}",
            tight.x,
            cell.x
        );
        assert!(
            (tight.y - cell.y).abs() < 1.0,
            "a tight quad came to {} points tall against a knob cell's {}",
            tight.y,
            cell.y
        );
        // And the roomy one costs exactly what a knob's scale is lifted by, which is the
        // whole of the trade the two fits are there to show.
        let roomy = drawn(QuadFit::Roomy, 4);
        assert!(
            (roomy.y - tight.y - END_LIFT).abs() < 1.0,
            "a roomy quad is {} points taller than a tight one, where the lift is {END_LIFT}",
            roomy.y - tight.y
        );
        // A dead dial is painted through a child, and a child that allocated in its parent
        // would stand the cell off the height model by an item spacing a dial. Two live and
        // two dead, so the two paths are drawn in one cell.
        let half = drawn(QuadFit::Roomy, 2);
        assert_eq!(
            (half.x, half.y),
            (roomy.x, roomy.y),
            "a quad with two dials dead came to {half:?} against a live one's {roomy:?}"
        );
        // Fewer dials leave their places empty, so a box of three oscillators stands in the
        // same cell as a box of four.
        for count in [1, 3] {
            let fewer = drawn_of(count, QuadFit::Roomy, count);
            assert_eq!(
                (fewer.x, fewer.y),
                (roomy.x, roomy.y),
                "a quad of {count} came to {fewer:?} against four's {roomy:?}"
            );
        }
    }
}

#[cfg(test)]
mod entry_tests {
    use super::*;

    /// Two knobs in one row address different entry buffers.
    ///
    /// The failure this is written against shipped: the buffer was keyed by the scope id
    /// alone, sibling knobs in a row share one, and clicking any readout put the whole row
    /// into entry against a single buffer, a panel of cents, milliseconds and bipolar pans
    /// all reading "100 %" at once. The same scope is the case that matters, since a
    /// differing scope was never the problem.
    #[test]
    fn two_knobs_in_one_scope_do_not_share_an_entry_buffer() {
        let scope = egui::Id::NULL.with("a row of knobs");
        let ids: Vec<egui::Id> = ["V1 Cents", "V1 Delay", "V1 Level", "V1 Pan"]
            .into_iter()
            .map(|name| entry_id(scope, name))
            .collect();

        for (i, a) in ids.iter().enumerate() {
            for (j, b) in ids.iter().enumerate() {
                assert!(
                    i == j || a != b,
                    "two parameters in one scope address the same buffer"
                );
            }
        }

        // And one knob keeps its own buffer between frames, which is the other half: an
        // id that varied per frame would drop the text the moment it was typed.
        assert_eq!(entry_id(scope, "V1 Cents"), entry_id(scope, "V1 Cents"));
    }
}
