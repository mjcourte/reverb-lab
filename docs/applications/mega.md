# Mega Delay

Two tap engines in parallel, each with its own time and its own four-tap grid.

## Why two engines and not one bigger one

[ADR-0063](../adr/0063-a-dual-delay-and-a-multitap-are-two-plugins.md) closed the obvious
route. A tap is a read on **each** of the stereo delay's lines while a tap's image is one
point, so one engine holding two different times makes every tap arrive twice from one
place: the layout smears. Growing that engine to eight taps gives more positions that are
not positions.

What it leaves unreachable is a real sound — a figure at one time *against* a figure at
another. The [Dual Delay](delay.md) has the two times and nothing to place inside them; the
[Multitap](multitap.md) places four arrivals but only within one lap.

Two engines reach it without reopening anything. Each holds **one** time across both its
lines, so each grid is unambiguous in exactly the way the Multitap's is. The pair is the new
thing, not the engine. [ADR-0066](../adr/0066-two-engines-is-the-only-honest-way-to-two-times.md)
carries the argument, including the part where this is a duplicated path and the project
treats those as a last resort.

Nothing here is a copy of the Multitap's code. `TapEngine` is its parameter group,
`tap_engine_setting` its resolve, and `engine_line` / `engine_taps` / `engine_mod` /
`engine_medium` its panel — nested or called twice. The Multitap nests the group without an
id prefix, so its controls keep the ids they shipped with.

## Parallel, not in series

Both engines read the same feed and neither hears the other. A chain would make B a
treatment of A rather than a second figure, and a host can already put two Multitaps in a
row if that is what is wanted.

## The panel

It is large: two six-row grids. That is the cost of showing both patterns at once, and it
is deliberate — half a patch behind a tab, when the point of the patch is how the halves
sit against each other, is worse than a tall window.

| Section | What it decides |
| --- | --- |
| Balance | How much of each engine reaches the output |
| Ducking | How far the whole wet path steps aside while the part plays |
| Output | The wet-only filters, the blend and the level |
| Medium | The device both engines run through, and how much of it |
| Modulation | The sweep over both lines, and the picture of it |
| Engine A / B | Each one's line and grid |

**One medium and one sweep, two lines and two grids.** ADR-0066 split the engines over tap
*times*, and only over those; what the repeats are made of was never part of that argument,
and two engines through one tape machine is an ordinary patch (ADR-0068). Damping and
diffusion stayed per engine and sit in its Line box, which is where `Near and Far` gets its
bright figure in front of a dark one.

Each engine puts its Line box above its grid, and the two engines sit side by side. Beside
the grid the Line box left a hole six knob rows deep, and stacking the engines made the
panel taller than a screen.

## Presets

Three, and each one needs both engines:

| Name | What it is |
| --- | --- |
| Three Against Four | A triplet figure against a straight one, both locked to the host |
| Near and Far | A short bright figure in front of a long dark one, at twice the time |
| Two Circles | Circular Delays twice over, at two lap lengths, each diffused |

A preset that silenced an engine, or set the two alike, would be a Multitap patch on a panel
twice the size. `every_preset_needs_both_engines` keeps one out of the list.

`Two Circles` diffuses its two engines by different amounts — more on the long lap than the
short one, so the far cluster keeps the softer edge and stays the far one rather than merely
the quieter one. The control itself is the Multitap's, since the engine is.

## The taps trade

Each tap carries **two** sends, named for where they land: on Engine A they read Send A and
Send B, on Engine B the other way round. Send A is the tap's share of its own engine's
feedback bus — the Multitap's single Send — and Send B is its share of the *other* engine's.

They are one budget, not two gains. The pair is weighed in the same normalising sum as the
base read, so raising the far one takes from the near one, and the two engines are a
two-line matrix whose column sums are still Feedback. Nothing the eight knobs can be set to
runs away; `--bin taproute` sweeps feedback to 1.5 and finds no setting that does
(ADR-0070). That is worth knowing because the obvious version of this control — each
engine's output into the other's input — diverges above about 0.4, which `--bin megacross`
measured before this shape replaced it.

What it buys is each engine's pattern turning up in the other's train. It does **not**
thicken the tail: routing a tap away simplifies its own engine's loop, so measured echo
density goes *down* as the cross goes up. `Trading Fours` is the preset that shows it.

The general case — tap `j` of line `i` feeding every line — is the network's input matrix
and belongs with the reverb, not here. Two lines is where one extra knob per tap still says
what it does.

## Why the shared boxes are a column and not a row

Medium and Modulation belong to the plugin rather than to either engine, so they are drawn
once. They sit in a third column beside the engines rather than in a row above them, which
is where they started: a tap grid is six knob rows deep and the shared boxes are not, so
above the engines they cost the panel their full height and beside them they cost it
nothing. The panel is 1404 tall that way against 1748 the other.
