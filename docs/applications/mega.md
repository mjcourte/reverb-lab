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

It is large: two six-row grids stack to most of two thousand points. That is the cost of
showing both patterns at once, and it is deliberate — half a patch behind a tab, when the
point of the patch is how the halves sit against each other, is worse than a tall window.

| Section | What it decides |
| --- | --- |
| Balance | How much of each engine reaches the output |
| Ducking | How far the whole wet path steps aside while the part plays |
| Output | The wet-only filters, the blend and the level |
| Engine A / B | Each one's medium, line, grid and sweep |

Within an engine the three short boxes stack in a column beside the grid, which is six rows
tall; side by side they left a hole under each of them as deep as the grid, and two engines
made that hole twice.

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
