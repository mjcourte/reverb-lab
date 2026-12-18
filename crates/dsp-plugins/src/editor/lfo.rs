//! The box every oscillator is drawn in, on every panel. `README.md`.
//!
//! What a panel supplies is what only it can know: the targets the oscillator moves, its
//! rate, and the picture of what it does, in the target's own units. The arrangement and
//! the four controls that shape the cycle are the same everywhere.

use super::layout::centred;
use super::metrics::{cell_width, SCOPE_KNOB_GAP, SHAPE_KNOBS};
use super::theme::{tinted, Tint};
use super::widgets::{knob, quad, secondary, QuadDial, QuadFit};
use nice_plug::prelude::*;

/// What the box is called, on every panel.
pub(crate) const LFO: &str = "LFO";

/// How much room a dial gets in a box of several oscillators, which is what the tap grid
/// gives it, so a quad reads the same in both.
pub(crate) const LFO_FIT: QuadFit = QuadFit::Roomy;

/// The four controls that shape one oscillator's cycle.
pub(crate) struct Wave<'a> {
    pub(crate) shape: &'a FloatParam,
    pub(crate) skew: &'a FloatParam,
    pub(crate) bias: &'a FloatParam,
    pub(crate) jitter: &'a FloatParam,
}

/// Which of a wave's four controls a cell turns.
type Pick = for<'a> fn(&'a Wave<'a>) -> &'a FloatParam;

/// One oscillator: what its dials and its line in the legend are called, and its wave.
///
/// The name is the target's, because with a fixed binding the target is what tells two
/// oscillators apart, and a dial's readout saying "Matrix" says which one is turning.
pub(crate) struct Osc<'a> {
    pub(crate) name: &'a str,
    pub(crate) wave: Wave<'a>,
}

/// The box's contents: `side` beside the picture, the wave under it.
///
/// `side` is the targets' Depth first, then Rate, then anything else that moves the
/// oscillator rather than a target. With one oscillator `tint` lights the whole box; with
/// several each is `Tint::voice(i)` in its dials and in its legend line, and `side` lights
/// its own quads the same way.
pub(crate) fn lfo_body(
    ui: &mut egui::Ui,
    tint: Option<Tint>,
    oscs: &[Osc<'_>],
    side: impl FnOnce(&mut egui::Ui),
    picture: impl FnOnce(&mut egui::Ui),
    setter: &ParamSetter,
) {
    debug_assert!(
        (1..=4).contains(&oscs.len()),
        "a box holds one to four oscillators"
    );
    let wave_width = cell_width(SHAPE_KNOBS);
    let body = |ui: &mut egui::Ui| {
        let top = ui.horizontal_top(|ui| {
            ui.vertical(side);
            ui.vertical(|ui| {
                let under_picture = ui.available_width() >= wave_width;
                let width = ui.vertical(picture).response.rect.width();
                if oscs.len() > 1 {
                    legend(ui, width, oscs);
                }
                if under_picture {
                    ui.add_space(SCOPE_KNOB_GAP);
                    centred(ui, width, wave_width, |ui| wave_row(ui, oscs, setter));
                }
                under_picture
            })
            .inner
        });
        // No room for the wave beside the side column, as in a column a panel wide,
        // puts it under the whole box: still under the trace, and the box four cells
        // across rather than five.
        if !top.inner {
            ui.add_space(SCOPE_KNOB_GAP);
            let width = top.response.rect.width();
            centred(ui, width, wave_width, |ui| wave_row(ui, oscs, setter));
        }
    };
    match tint {
        Some(tint) if oscs.len() == 1 => tinted(ui, tint, body),
        _ => body(ui),
    }
}

/// Shape, Skew, Bias and Jitter: a knob each for one oscillator, a quad each for several.
fn wave_row(ui: &mut egui::Ui, oscs: &[Osc<'_>], setter: &ParamSetter) {
    if let [one] = oscs {
        let w = &one.wave;
        knob(ui, "Shape", w.shape, setter);
        knob(ui, "Skew", w.skew, setter);
        knob(ui, "Bias", w.bias, setter);
        knob(ui, "Jitter", w.jitter, setter);
        return;
    }
    let cells: [(&str, Pick); SHAPE_KNOBS] = [
        ("Shape", |w| w.shape),
        ("Skew", |w| w.skew),
        ("Bias", |w| w.bias),
        ("Jitter", |w| w.jitter),
    ];
    for (label, pick) in cells {
        quad(ui, label, &osc_dials(oscs, pick), setter, LFO_FIT);
    }
}

/// A quad's dials over several oscillators, one each, lit by its voice.
pub(crate) fn osc_dials<'a>(oscs: &'a [Osc<'a>], pick: Pick) -> Vec<QuadDial<'a, FloatParam>> {
    oscs.iter()
        .enumerate()
        .map(|(i, o)| QuadDial {
            name: o.name,
            tint: Tint::voice(i),
            param: pick(&o.wave),
            enabled: true,
        })
        .collect()
}

/// Which colour is which target, under the picture that draws them.
fn legend(ui: &mut egui::Ui, width: f32, oscs: &[Osc<'_>]) {
    let names: Vec<_> = oscs
        .iter()
        .enumerate()
        .map(|(i, o)| secondary(ui, o.name).color(Tint::voice(i).lead()))
        .collect();
    // Measured from the galleys rather than guessed, so the run centres under the picture.
    let gap = ui.spacing().item_spacing.x * 2.0;
    let inner = names
        .iter()
        .map(|t| {
            let galley = egui::WidgetText::from(t.clone()).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            galley.size().x
        })
        .sum::<f32>()
        + gap * (names.len() - 1) as f32;
    centred(ui, width, inner, |ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for name in names {
            ui.label(name);
        }
    });
}
