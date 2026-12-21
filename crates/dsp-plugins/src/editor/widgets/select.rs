//! Picking one of a set: segmented buttons, a drop-down, and the preset menu.
//!
//! Which one a parameter gets is the table in `../README.md`: buttons where seeing every
//! option at once beats opening a list, a drop-down where the list is long enough that the
//! buttons would wrap and push a section off the bottom of the window.

use nice_plug::prelude::*;

use super::super::metrics::*;
use super::text::{explain, secondary};
use crate::params::{OutputMode, SendTargets};

/// A run of pills, one per label, reporting which was clicked.
///
/// The one place a set of options is painted. What differs between the callers is the
/// container, not the pill: named choices wrap into a grid, a count must not, and a
/// two-variant switch shares a line with its caption. So the wrap is the caller's and
/// everything inside it is here.
pub(crate) fn pills<L: AsRef<str>>(
    ui: &mut egui::Ui,
    selected: usize,
    labels: impl IntoIterator<Item = L>,
) -> Option<usize> {
    ui.spacing_mut().item_spacing = PILL_GAP;
    let mut clicked = None;
    for (i, label) in labels.into_iter().enumerate() {
        if ui.selectable_label(selected == i, label.as_ref()).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// A group of segmented buttons for an enum parameter.
///
/// egui selectable labels driven through `ParamSetter`, with the begin/set/end gesture
/// calls the host needs in order to record the change as automation. `Enum::variants`
/// supplies the names and `from_index` the values, so this works for any enum parameter
/// without naming its variants here.
///
/// The caption sits **above** the buttons rather than in a column beside them, so a
/// selector does not widen the panel it sits in by a whole `LABEL_WIDTH`.
///
/// Used where seeing every option at once beats opening a list. Long lists go to
/// `dropdown`, because these buttons wrap and a wrapped selector can push a section off
/// the bottom of the window.
pub(crate) fn choice<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let group = ui.vertical(|ui| {
        // Bounded so a long variant name wraps instead of widening the panel, and narrow
        // enough that four short names stack two by two.
        ui.set_max_width(CHOICE_WIDTH);
        ui.label(secondary(ui, label));
        ui.horizontal_wrapped(|ui| {
            if let Some(i) = pills(ui, param.value().to_index(), T::variants().iter().copied()) {
                set_variant(param, i, setter);
            }
        });
    });
    explain(group.response, param.name());
}

/// The same buttons as [`choice`], on one line with the caption, and never wrapped.
///
/// A two-variant switch under `choice`'s width cap spends a whole row on the wrap and buys
/// nothing by it.
pub(crate) fn choice_row<T>(
    ui: &mut egui::Ui,
    label: &str,
    param: &EnumParam<T>,
    setter: &ParamSetter,
) where
    T: Enum + PartialEq + Copy + 'static,
{
    let group = ui.horizontal(|ui| {
        ui.label(secondary(ui, label));
        if let Some(i) = pills(ui, param.value().to_index(), T::variants().iter().copied()) {
            set_variant(param, i, setter);
        }
    });
    explain(group.response, param.name());
}

/// A captioned dropdown for an enum parameter, where [`choice`] would be a row of buttons.
///
/// Caption above rather than beside, unlike [`dropdown`], which is the Lab's row form and
/// wants a column of labels to line up with.
///
/// For a chooser whose variants are a *mode* rather than a voicing: read once when setting
/// the patch up, so one line of height rather than four. `choice` stays for the ones a hand
/// moves about while listening.
pub(crate) fn picker<T>(ui: &mut egui::Ui, label: &str, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    // Horizontal, so a header grows sideways rather than taller: a caption stacked above
    // its own control is a second row, and in a title bar that pushes every panel down.
    let group = ui.horizontal(|ui| {
        ui.label(secondary(ui, label));
        let current = param.value();
        let names = T::variants();
        let shown = names
            .iter()
            .enumerate()
            .find(|(i, _)| T::from_index(*i) == current)
            .map_or("", |(_, name)| *name);
        egui::ComboBox::from_id_salt(label)
            .selected_text(shown)
            .width(CHOICE_WIDTH)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    let variant = T::from_index(i);
                    if ui.selectable_label(current == variant, *name).clicked() {
                        setter.begin_set_parameter(param);
                        setter.set_parameter(param, variant);
                        setter.end_set_parameter(param);
                    }
                }
            });
    });
    explain(group.response, param.name());
}

/// Output: Insert or Send, captioned beside as the Input `picker` is so the two read as a
/// pair.
///
/// Pills rather than a `picker`, because this is not a parameter and has no `EnumParam` to
/// hand one: a click writes the levels through `OutputMode`, which keeps the state.
pub(crate) fn output_mode(
    ui: &mut egui::Ui,
    mode: &OutputMode,
    targets: &SendTargets<'_>,
    setter: &ParamSetter,
) {
    let group = ui.horizontal(|ui| {
        ui.label(secondary(ui, "Output"));
        match pills(ui, mode.is_send() as usize, ["Insert", "Send"]) {
            Some(0) => mode.enter_insert(targets, setter),
            Some(_) => mode.enter_send(targets, setter),
            None => {}
        }
    });
    explain(group.response, "Output Mode");
}

/// A group of segmented buttons for a small integer parameter.
///
/// A count is a choice and not a quantity you aim at, and `knob` maps the whole travel onto
/// the range, so four values sit a third of a travel apart and reading the next one takes a
/// deliberate pull: a knob that sticks.
///
/// Captioned above like `choice`, for the same reason.
pub(crate) fn steps(ui: &mut egui::Ui, label: &str, param: &IntParam, setter: &ParamSetter) {
    let group = ui.vertical(|ui| {
        ui.label(secondary(ui, label));
        // One row, and no `CHOICE_WIDTH` cap on it. A count is a ruler, so the gap between
        // two values is a distance and a wrap puts the last mark under the first, saying
        // the scale restarts there. Named choices wrap into a tidy grid instead.
        ui.horizontal(|ui| {
            // The ends are read off the parameter rather than passed in, so the buttons
            // cannot offer a value the host would clamp.
            let lo = param.preview_plain(0.0);
            let hi = param.preview_plain(1.0);
            if let Some(i) = pills(
                ui,
                pill_of(param.value(), lo),
                (lo..=hi).map(|v| v.to_string()),
            ) {
                setter.begin_set_parameter(param);
                setter.set_parameter(param, value_of(i, lo));
                setter.end_set_parameter(param);
            }
        });
    });
    explain(group.response, param.name());
}

/// An enum parameter as a drop-down.
///
/// One row whatever the count, and unlike a slider it shows the options without dragging
/// through them. The segmented buttons below are fine for two options and bad for more;
/// `README.md` has the row counts that decided it.
pub(crate) fn dropdown<T>(
    ui: &mut egui::Ui,
    label: &str,
    param: &EnumParam<T>,
    setter: &ParamSetter,
) where
    T: Enum + PartialEq + Copy + 'static,
{
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_SPACING;
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], egui::Label::new(label));
        let current = param.value();
        let names = T::variants();
        egui::ComboBox::from_id_salt(label)
            .selected_text(names[current.to_index()])
            .width(SLIDER_WIDTH)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    let variant = T::from_index(i);
                    if ui.selectable_label(current == variant, *name).clicked() {
                        setter.begin_set_parameter(param);
                        setter.set_parameter(param, variant);
                        setter.end_set_parameter(param);
                    }
                }
            });
    });
    explain(row.response, param.name());
}

/// An enum drop-down without the fixed-width label a column row gives it.
///
/// In the title row there is no column to line up with, so `dropdown`'s `LABEL_WIDTH`
/// would be a gap rather than an alignment.
pub(crate) fn dropdown_compact<T>(ui: &mut egui::Ui, param: &EnumParam<T>, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    let current = param.value();
    let names = T::variants();
    let response = egui::ComboBox::from_id_salt(param.name())
        .selected_text(names[current.to_index()])
        .width(SLIDER_WIDTH)
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                let variant = T::from_index(i);
                if ui.selectable_label(current == variant, *name).clicked() {
                    setter.begin_set_parameter(param);
                    setter.set_parameter(param, variant);
                    setter.end_set_parameter(param);
                }
            }
        });
    explain(response.response, param.name());
}

/// The factory preset list, as a drop-down over a front end's own table.
///
/// Returns the index clicked, and nothing else: applying a preset and deciding whether the
/// patch is still that preset are the caller's, because a table's figures and the rule for
/// when a name stops being true are what differ between front ends. The Reverb's rule is a
/// settling check rather than a comparison, which is why that is not in here.
///
/// `describe` hands back a name and a hover note. A slice and an accessor rather than an
/// iterator of pairs: the name of the picked entry is wanted before the list is walked, and
/// the list is walked only while the menu is open.
///
/// `width` is the caller's because a narrow panel cannot afford the wide one. See
/// `PRESET_MENU_WIDTH` and the constant beside it.
pub(crate) fn preset_menu<T>(
    ui: &mut egui::Ui,
    id: &str,
    width: f32,
    presets: &[T],
    picked: Option<usize>,
    describe: impl Fn(&T) -> (&'static str, &'static str),
) -> Option<usize> {
    preset_menu_headed(ui, id, width, presets, picked, describe, |_| None)
}

/// [`preset_menu`] for a front end that also offers presets from the plugins it contains
/// (ADR-0077): `heading` names the home of each entry, `None` for the plugin's own, and a
/// heading is drawn wherever the home changes, so the menu says where each run lives.
pub(crate) fn preset_menu_headed<T>(
    ui: &mut egui::Ui,
    id: &str,
    width: f32,
    presets: &[T],
    picked: Option<usize>,
    describe: impl Fn(&T) -> (&'static str, &'static str),
    heading: impl Fn(&T) -> Option<&'static str>,
) -> Option<usize> {
    let mut clicked = None;
    ui.label("Presets");
    egui::ComboBox::from_id_salt(id)
        .selected_text(picked.map_or("", |i| describe(&presets[i]).0))
        .width(width)
        .show_ui(ui, |ui| {
            let mut home = None;
            for (i, preset) in presets.iter().enumerate() {
                if heading(preset) != home {
                    home = heading(preset);
                    if let Some(name) = home {
                        ui.separator();
                        ui.label(secondary(ui, name));
                    }
                }
                let (name, note) = describe(preset);
                if ui
                    .selectable_label(picked == Some(i), name)
                    .on_hover_text(note)
                    .clicked()
                {
                    clicked = Some(i);
                }
            }
        });
    clicked
}

/// Set an enum parameter to the variant at `index`, as a gesture the host records.
fn set_variant<T>(param: &EnumParam<T>, index: usize, setter: &ParamSetter)
where
    T: Enum + PartialEq + Copy + 'static,
{
    setter.begin_set_parameter(param);
    setter.set_parameter(param, T::from_index(index));
    setter.end_set_parameter(param);
}

/// Which pill a count sits under, and which count a pill sets.
///
/// Free functions for the reason `knob_step` is one: the only range in the suite that
/// takes these starts at one, so an off-by-one here points a count at its neighbour and
/// nothing in a render would show it, the default pill being right either way.
fn pill_of(value: i32, lo: i32) -> usize {
    (value - lo).max(0) as usize
}

fn value_of(index: usize, lo: i32) -> i32 {
    lo + index as i32
}

/// A row of tabs, reporting which was clicked.
///
/// Each is a pill, so a tab reads as one choice of a set like any other here. A tab whose
/// second value is `Some(true)` carries a dot under it in the accent: what it opens onto is
/// working while it is shut. `None` is a tab that has no such state to say.
pub(crate) fn tabs(ui: &mut egui::Ui, open: usize, tabs: &[(&str, Option<bool>)]) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = PILL_GAP;
        for (i, &(label, live)) in tabs.iter().enumerate() {
            let tab = ui.selectable_label(open == i, label);
            if live == Some(true) {
                let r = tab.rect;
                ui.painter().circle_filled(
                    egui::pos2(r.center().x, r.bottom() + TAB_DOT_RADIUS + 1.0),
                    TAB_DOT_RADIUS,
                    ui.visuals().selection.bg_fill,
                );
            }
            if tab.clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// The dot under a tab whose stage is working.
const TAB_DOT_RADIUS: f32 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// A count and its pill agree, on a range that does not start at zero.
    ///
    /// Mutation-prone in one direction only: drop the `lo` from either function and the
    /// Phaser's two-notch default still lights the right pill, because 2 - 1 and 1 + 1
    /// are the same arithmetic read two ways. The ends are what tell them apart.
    #[test]
    fn a_count_and_its_pill_agree_on_a_range_that_starts_at_one() {
        let (lo, hi) = (1, 6);
        for value in lo..=hi {
            let pill = pill_of(value, lo);
            assert!(
                pill < (hi - lo + 1) as usize,
                "{value} is off the end at {pill}"
            );
            assert_eq!(
                value_of(pill, lo),
                value,
                "{value} came back as another count"
            );
        }
        assert_eq!(pill_of(lo, lo), 0, "the first count is not the first pill");
        assert_eq!(value_of(0, lo), lo, "the first pill is not the first count");
    }
}
