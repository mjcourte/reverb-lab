# 35. Every continuous control is a knob, and the panel shows only what is live

Accepted. Builds on [0034](0034-the-knob-is-written-here-and-the-wheel-turns-it-without-a-click.md),
which added the knob as a sixth primitive beside five full-width rows.

## Context

With the knob available, the question was where to use it. Using it for the five controls
of R40's cluster and leaving everything else a slider would have meant two visual
languages for the same kind of thing — a continuous value — with nothing but history to
say which control got which.

Measuring it settled a second question. A `ParamSlider` row is 378 points wide and 22
tall; a knob cell is 78 by 108. A knob is five times the area per control, so converting
everything should have made the editor far taller. It did not, because a row wastes its
width: three knobs fit across where one slider went, and four columns fit in a 1672-point
window where three had been drawn with 450 points of it empty.

## Decision

Every continuous parameter is a knob. The `row` primitive is deleted rather than left
unused, and with it the last use of `nice_plug_egui::widgets` — the editor now draws all
of its own controls.

Three things follow from the knob being small, and each is a rule rather than a one-off:

**A knob states its own ends.** They are formatted by calling the parameter's own
`normalized_value_to_string` at 0 and 1, never read off a `FloatRange`. That is what makes
a dynamic end work: the delay times are a plain 0..1 parameter whose formatter runs the
value through `DelayRange`, so the ends follow the Range drop-down from `0.1–20` to
`100–2000` without the editor knowing that `DelayRange` exists.

**A cell shows whichever parameter is live.** `process` picks the delay time from either
the Time parameters or the Div ones, and the other pair then contributes nothing at all.
A panel showing both shows two controls that do not reach the audio, which is worse than
not showing them: turning one does nothing and says nothing about why. This is not the
kind of mode [0029](0029-what-is-allowed-to-be-a-mode.md) refuses — that rule is about the
signal path, where a second structure has to earn itself. Here there is one structure, one
live parameter, and a cell that shows which. The obstruction is already in the code; the
editor was simply not reflecting it.

**A target is named once.** Six knobs reading Delay Depth, Delay Rate, Reverb Depth,
Reverb Rate, Matrix Depth and Matrix Rate repeat the target three times and the quantity
twice, and at 78 points it is the repeated half that survives truncation. Captioned, they
read Depth and Rate under a heading that says what they modulate. A caption costs a line
and saves more: a group wraps as a unit, so three pairs fit two per row where six loose
knobs wrapped four-and-two.

## Consequences

The window is fixed at 1672×941 ([0032](0032-the-background-artwork-fixes-the-editor-size.md))
and the layout now fits inside it, which it did not before: the columns were modelled to
scroll. `the_layout_fits_the_artwork` asserts that the tallest column fits in what the
chrome, the band and the region map leave, so a section moved between columns cannot
quietly push a row behind the map. Making that test honest is what forced the last three
changes: a band at the top for the output chain, Channel Mode into the title row, and the
four delay toggles paired two to a row.

The height model grew a third count — captioned rows are taller than plain ones — and
`the_column_counts_match_the_layout` reads all three back out of this file. That test has
now caught a miscount on every single layout change in this ticket, which is the argument
for counting from the source rather than by hand.

Hiding an inert control is one answer to R57 and does not generalise to the rest of it.
It works here because there is another control to show in the same place. Where a control
is inert with nothing to replace it — the right-hand side in mono, Ring Separation at one
ring — the choice is still disable or hide, and R57 still owns it.
