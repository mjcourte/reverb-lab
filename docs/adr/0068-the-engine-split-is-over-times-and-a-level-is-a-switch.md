# 0068 — The engine split is over times only, and a level is the switch a count was pretending to be

## Status

Accepted. Narrows ADR-0066 without superseding it.

## Context

Three things on the two tap panels turned out to be controls that could not be used, or
could be used to say two contradictory things at once.

**The Count selector and the Level row.** The grid carried both a tap count and four tap
levels. They are two ways of saying one thing, and they could disagree: a count of two
with the third tap at 80 % drew a knob that was set, lit and silent. Nothing resolved the
contradiction, because the resolve read the count and the panel drew both.

**The Multitap's cross-feed.** Cross-feed only moves the output when the two sides carry
different signals. This plugin is one line read four times, so its two sides are the same
line and the control was measured dead everywhere except Stereo → Stereo below full
Spread — and the one preset that set it (`Circulating`) sits at full Spread, where it is
dead twice over.

**The Mega's two medium boxes and two modulation boxes.** ADR-0066 split the engines so
each could hold its own time, because a grid whose taps read per channel smears when one
engine carries two times. That argument is about *times*. It was applied to the whole
parameter group, so the panel grew two of everything — two Device pickers, two Characters,
two sweep sections — and the patch became something nobody could read at a glance.

## Decision

**Level is the on switch.** There is no Count. The grid's length is the index of the last
tap whose Level or Send is above zero, and the same function (`live_taps`) decides what the
panel draws and what the resolve reads, so the two cannot disagree. A hole in the middle
does not shorten the grid: a quiet T2 between two loud ones leaves T3 and T4 reachable.

**The Multitap has no cross-feed.** Removed rather than hidden. The resolve asks for
`(0.0, 0.0)` and a test keeps the parameter id gone.

**The split is over times, and over what a line does to its own repeats.** The Mega holds
two engines with their own time, offset, feedback, damping, diffusion, spread and grid,
and *one* medium and *one* sweep between them. Two engines through one tape machine is an
ordinary patch; two tap grids on one time is not, which is the whole of ADR-0066.

Damping and diffusion stayed per engine, and moved out of the Medium box into the Line
box to say so. The case that decides it is `Near and Far`: a bright figure in front of a
dark one is a damping cutoff — 11 kHz against 2.8 — not a device, and sharing the device
costs that preset nothing.

**The spacing dials read one unit at a time.** A toggle above the row switches the whole
row between multiples of the base time and milliseconds. It is a view select: it writes to
`unit_state`, which is `#[persist]` rather than a parameter, so it is not automatable and
cannot be a second way to set a time.

## Consequences

The Mega's panel went from 2212 points tall to 1646, and the two engines now sit side by
side rather than stacked — beside its grid, an engine's Line box left a hole six knob rows
deep, and two of those made a panel taller than a screen.

Three of the Mega's presets carried a medium on engine B only, so the shared value is B's
and now reaches A as well. `Near and Far` is the one where that is a real loss, and its
character came down from 0.7 to 0.45 because both figures run through it now.

The Mega's parameter ids changed: its medium and sweep lost their `a_`/`b_` prefixes. The
plugin shipped one commit before this, so no patch worth keeping is affected.

A tap count is no longer a thing a preset can state, so the preset tables lost the field.
Every preset's levels already agreed with its stated count — checked by a migration test
before the field was removed — so no preset changed.
