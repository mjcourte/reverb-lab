//! Every colour the editor draws with, and the `Visuals` the panels read them through.
//!
//! Nothing here is a size, and `metrics.rs` holds no colour, which is the whole of the
//! split between the two. A widget asks `ui.visuals()` rather than naming a colour, so a
//! knob track, a border and a label all follow this file without knowing it exists; the
//! exceptions are the ones a panel means to say something with, which are [`Tint`].

/// The Okabe-Ito qualitative palette, which is the colour-blind-safe set.
///
/// Eight colours chosen to stay distinguishable under the common forms of colour blindness.
/// They are used here because distinguishable is the whole requirement: a set of traces
/// says which voice is which by colour, and a palette picked by eye says it only to an eye
/// like the one that picked it.
///
/// Two of the eight are left out. Black, because the ground is black already; and yellow,
/// because at this stroke it is brighter than the labels beside it and a voice would be
/// reading as a warning.
mod okabe_ito {
    use egui::Color32;

    pub const ORANGE: Color32 = Color32::from_rgb(0xE6, 0x9F, 0x00);
    pub const SKY_BLUE: Color32 = Color32::from_rgb(0x56, 0xB4, 0xE9);
    pub const BLUISH_GREEN: Color32 = Color32::from_rgb(0x00, 0x9E, 0x73);
    pub const BLUE: Color32 = Color32::from_rgb(0x00, 0x72, 0xB2);
    pub const VERMILLION: Color32 = Color32::from_rgb(0xD5, 0x5E, 0x00);
    pub const REDDISH_PURPLE: Color32 = Color32::from_rgb(0xCC, 0x79, 0xA7);
}

/// The colour a control is filled or lit with: a knob's arc, a chosen pill, a meter.
///
/// The palette's **blue** rather than its sky blue, because this one sits behind white
/// text in a chosen pill and the lighter it gets the less that reads. The sky blue is the
/// first voice instead, where it is a line on a dark box and wants to be bright.
const ACCENT: egui::Color32 = okabe_ito::BLUE;

/// One colour per voice, in the order a panel hands them out.
///
/// Sky blue leads because it is nearest the accent the editor already had, so a panel with
/// one voice looks like it always did. Orange is second because it is the furthest from
/// the first, which is the pair most panels actually draw: two lines, two engines, a left
/// and a right.
const VOICES: [egui::Color32; 5] = [
    okabe_ito::SKY_BLUE,
    okabe_ito::ORANGE,
    okabe_ito::BLUISH_GREEN,
    okabe_ito::VERMILLION,
    okabe_ito::REDDISH_PURPLE,
];

/// How many voices a single control can show at once.
///
/// Four, because the widest grid here is four taps and a band thinner than a point stops
/// reading as a band. A control touching more than this many says so with its first four.
pub(crate) const MAX_BANDS: usize = 4;

/// Which voices a control belongs to, as the colours it is drawn in.
///
/// A tint is an **association**, not decoration: a trace drawn in it and a knob lit with it
/// are the same voice, which is what lets a four-tap picture be read against the grid under
/// it.
///
/// A control that moves more than one voice carries one band per voice rather than a
/// separate colour meaning "several". That is the whole reason this is a list: "this moves
/// the left and the right" is a more useful thing to say than "this moves everything", and
/// it is the same sentence the picture above is already saying.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Tint {
    bands: [egui::Color32; MAX_BANDS],
    count: usize,
}

impl Tint {
    /// One voice: a tap, a line, a read, whichever the panel counts in.
    pub(crate) fn voice(i: usize) -> Self {
        Tint {
            bands: [VOICES[i % VOICES.len()]; MAX_BANDS],
            count: 1,
        }
    }

    /// Every voice this control moves, in the order the panel counts them.
    ///
    /// Past [`MAX_BANDS`] the rest are dropped rather than squeezed in, four bands in a
    /// track this thick already being the point where one stops being a band.
    pub(crate) fn shared(voices: &[usize]) -> Self {
        debug_assert!(!voices.is_empty(), "a tint of no voices says nothing");
        let mut bands = [VOICES[0]; MAX_BANDS];
        let count = voices.len().clamp(1, MAX_BANDS);
        for (band, &voice) in bands.iter_mut().zip(voices.iter()) {
            *band = VOICES[voice % VOICES.len()];
        }
        Tint { bands, count }
    }

    /// The colours, outermost first.
    pub(crate) fn bands(&self) -> &[egui::Color32] {
        &self.bands[..self.count]
    }

    /// The one colour to use where there is only room for one: a chosen pill, a switch.
    pub(crate) fn lead(&self) -> egui::Color32 {
        self.bands[0]
    }
}

/// The ground the whole editor is drawn on.
///
/// Flat. It was a 2-bit noise field baked in as a 2.9 MB PNG and uploaded as a seven
/// megabyte texture, which is gone for two reasons: the texture was cached for the life of
/// the editor and did not survive the graphics context being recreated, so a host that
/// reset the device left the editor on bare grey until it was reopened; and the artwork
/// was most of the binary.
pub(crate) const GROUND: egui::Color32 = egui::Color32::from_gray(32);

/// How much of the ground shows through a section's panel.
pub(super) const PANEL_ALPHA: u8 = 150;

/// A section's fill, its hairline and its shadow.
///
/// Darker than the ground by an alpha rather than by a colour, so a panel reads as a recess
/// in it rather than a rectangle laid on top. The hairline is the opposite tone, which
/// stops two stacked panels reading as one tall one where their shadows overlap.
pub(super) const PANEL_FILL: egui::Color32 = egui::Color32::from_black_alpha(PANEL_ALPHA);
pub(super) const PANEL_SHADOW: egui::Color32 = egui::Color32::from_black_alpha(160);

/// A function rather than a constant beside the two above, `from_white_alpha` being the one
/// of the pair egui does not offer as `const`.
pub(super) fn panel_hairline() -> egui::Color32 {
    egui::Color32::from_white_alpha(18)
}

/// The visuals every panel is drawn under.
///
/// Dark whatever the host asked for: the panels, their hairlines and the text are all built
/// for a dark ground, and a host reporting a light theme would otherwise put light panels
/// and dark text over it. A light finish is not a flag away, it is a second palette.
pub(crate) fn visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    // Both halves of the selection, or a chosen pill takes the accent and the ring around
    // it keeps egui's.
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke.color = CHROME_TEXT;
    // egui's dark theme carries two blues of its own that nothing here chose. They are
    // barely seen, the editor having no links and one text field, and that is the reason
    // to deal with them rather than to leave them: a second blue beside the palette's is
    // what makes a palette stop meaning anything, and it would be found by eye on the one
    // day it mattered. `no_colour_in_the_visuals_is_one_the_palette_did_not_choose` is
    // what finds them now.
    visuals.hyperlink_color = ACCENT;
    visuals.text_cursor.stroke.color = CHROME_TEXT;
    visuals
}

/// The light grey the chrome writes in: a caret, the ring around a selection.
///
/// Not white. White against this ground is the one value that reads as a highlight in its
/// own right, and neither of these is one.
const CHROME_TEXT: egui::Color32 = egui::Color32::from_gray(240);

/// The copyright mark in the corner of every window.
///
/// An alpha over the ground rather than a grey of its own, so it stays a mark at whatever
/// the ground becomes. Low enough to read as a signature and not as a label: the eye finds
/// it when it looks for it and passes over it otherwise, which is the whole brief.
pub(super) fn watermark() -> egui::Color32 {
    egui::Color32::from_white_alpha(105)
}

/// Draw a run of controls in the colours of the voices they move.
///
/// The tint becomes the accent for what is inside, so a chosen pill and a switch follow it
/// without taking a colour argument, and a knob reads [`current`] to draw its track in
/// every band at once. That is the whole reason this is ambient rather than a second knob
/// for each combination of tint and the three things a knob already varies by.
///
/// It sets and restores rather than opening a child `Ui`, which is not fussiness: a child
/// cannot say how wide it is until its contents are in, so a run of knobs inside one stops
/// wrapping and a four-knob row runs on to six. `widgets/knob.rs` carries the same warning
/// about `add_enabled_ui` for the same reason.
pub(crate) fn tinted(ui: &mut egui::Ui, tint: Tint, body: impl FnOnce(&mut egui::Ui)) {
    struct Restore(Option<Tint>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|t| t.set(self.0));
        }
    }

    let was_accent = ui.visuals().selection.bg_fill;
    let _restore = Restore(CURRENT.with(|t| t.replace(Some(tint))));
    ui.visuals_mut().selection.bg_fill = tint.lead();
    body(ui);
    ui.visuals_mut().selection.bg_fill = was_accent;
}

thread_local! {
    /// The tint the controls being drawn belong to, if any.
    ///
    /// A thread local rather than something on the `Ui` because a `Ui` carries no room for
    /// one, and the alternative was to thread a colour through every widget that might one
    /// day want it. Restored by a guard rather than after the call, for the reason
    /// `while_measuring` gives: this outlives a panic, where state on a `Ui` would not.
    static CURRENT: std::cell::Cell<Option<Tint>> = const { std::cell::Cell::new(None) };
}

/// Which voices the control being drawn belongs to, if a caller said.
pub(crate) fn current() -> Option<Tint> {
    CURRENT.with(|t| t.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every colour in the visuals, with a name to report it by.
    fn every_colour(v: &egui::Visuals) -> Vec<(String, egui::Color32)> {
        let mut out: Vec<(String, egui::Color32)> = [
            ("selection.bg_fill", v.selection.bg_fill),
            ("selection.stroke", v.selection.stroke.color),
            ("hyperlink_color", v.hyperlink_color),
            ("faint_bg_color", v.faint_bg_color),
            ("extreme_bg_color", v.extreme_bg_color),
            ("text_cursor", v.text_cursor.stroke.color),
            ("panel_fill", v.panel_fill),
            ("window_fill", v.window_fill),
            ("window_stroke", v.window_stroke.color),
        ]
        .map(|(name, c)| (name.to_string(), c))
        .to_vec();
        let widgets = [
            ("noninteractive", &v.widgets.noninteractive),
            ("inactive", &v.widgets.inactive),
            ("hovered", &v.widgets.hovered),
            ("active", &v.widgets.active),
            ("open", &v.widgets.open),
        ];
        for (name, w) in widgets {
            out.push((format!("{name}.bg_fill"), w.bg_fill));
            out.push((format!("{name}.weak_bg_fill"), w.weak_bg_fill));
            out.push((format!("{name}.bg_stroke"), w.bg_stroke.color));
            out.push((format!("{name}.fg_stroke"), w.fg_stroke.color));
        }
        out
    }

    /// A colour with no hue: the greys the chrome is built from.
    fn is_grey(c: egui::Color32) -> bool {
        c.r() == c.g() && c.g() == c.b()
    }

    fn in_palette(c: egui::Color32) -> bool {
        let mut known = VOICES.to_vec();
        known.push(ACCENT);
        known.contains(&c)
    }

    /// A tint is one band per voice, and never more than a track can hold.
    #[test]
    fn a_tint_names_its_voices_and_leads_with_the_first() {
        assert_eq!(Tint::voice(1).bands(), [VOICES[1]]);
        assert_eq!(Tint::shared(&[0, 2]).bands(), [VOICES[0], VOICES[2]]);
        assert_eq!(Tint::shared(&[0, 1, 2, 3, 4]).bands().len(), MAX_BANDS);
        assert_eq!(Tint::shared(&[3, 0]).lead(), VOICES[3]);
    }

    /// The editor draws no colour it did not choose.
    ///
    /// egui's dark theme ships several blues of its own: the hyperlink, the text cursor and
    /// the ring around a selection. They are nobody's decision here, and a second blue
    /// beside the palette's is the thing that makes a palette stop meaning anything. Every
    /// colour is therefore either grey, which is the chrome, or one of the palette's.
    #[test]
    fn no_colour_in_the_visuals_is_one_the_palette_did_not_choose() {
        let v = visuals();
        let strays: Vec<String> = every_colour(&v)
            .into_iter()
            .filter(|(_, c)| !is_grey(*c) && !in_palette(*c))
            .map(|(name, c)| format!("{name} is {c:?}"))
            .collect();
        assert!(
            strays.is_empty(),
            "these are neither grey nor in the palette: {strays:?}"
        );
    }
}
