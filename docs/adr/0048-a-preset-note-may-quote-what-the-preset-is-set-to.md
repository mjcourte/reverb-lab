# ADR-0048: A preset note may quote a figure, and only one the preset is set to

## Status

Accepted. Answers the question ADR-0045 left open, and replaces the rule it describes.

## Context

Preset notes were forbidden from carrying figures. The ban was right when it was written:
a preset was a pile of plugin parameters, nothing could play one, and two notes had quoted
mixing times that reproduce under no method available (R52). A claim nobody can check is
worse than no claim, so the test banned the shape of one — a number followed by a unit.

R53 removed the reason. A preset is `reverb_core::Settings` now (ADR-0045), so what a
preset is set to is data, and a note that quotes it can be checked against it. What stayed
in the way was the fear of parsing prose, which turns out to be the wrong fear: a note does
not need to be understood, only scanned.

The preset that forced it is the dual-digital one (R77), whose identity *is* its figures —
398 ms against 798 is the patch, and a note that says "a short side and a long one" has
thrown away what the preset is for.

## Decision

A note may quote a figure if the preset is set to it. The test scans for
`<number> <unit>` pairs and checks each against the settings in that unit: milliseconds
against the delay times, pre-delay, sweep depth and the gate's envelope; hertz against the
damping and the filters and the rates; per cent against the feedbacks, the levels and the
macros; `x` against size and tap spacing. A figure in a unit nothing is stored in passes,
and a bare number passes, because in prose it is a count rather than a claim — "three
arrivals" is not a measurement.

The tolerance is half a unit, so a note may round what it quotes and may not round it into
a different figure: 797.5 ms may be written 798, and 399 fails.

**Measured figures are still not allowed**, and the rule has not moved: a decay time, a
mixing time or an echo density belongs in `reverb-measure` and `README.md`, which
regenerate them. The distinction this draws is between what a preset *is* — its settings,
which are facts about the configuration — and what it *does*, which is a measurement and
changes when the engine does.

## Consequences

A note is documentation that cannot rot: change a preset's delay time and the test fails
pointing at the sentence that still quotes the old one.

The scan is deliberately simple and will miss things a reader would not — a note that says
"two thirds of a beat" is unchecked, and so is one that quotes a figure in a unit the
settings do not use. That is the same trade the layout scanner makes in the editor: a
cheap check that fails loudly beats an exact one nobody maintains.
