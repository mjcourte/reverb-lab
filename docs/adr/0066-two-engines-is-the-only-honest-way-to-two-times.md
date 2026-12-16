# ADR-0066: Two tap engines, because widening one is what ADR-0063 closed

**Status** Accepted · **Date** 2026-12-15 · **Extends** [ADR-0063](0063-a-dual-delay-and-a-multitap-are-two-plugins.md) (which split the Delay in two and gave the reason this record applies in the other direction)

## Context

ADR-0063 split the old Delay front end because two independent times and a tap grid are one
mechanism asked to mean two things: a tap is a read on **each** of the stereo delay's lines,
while a tap's image is one point, so the moment the two times differ every tap arrives twice
from one place and the layout smears. The Multitap took one time and the full grid; the Dual
Delay took two times and no grid.

That leaves a real sound unreachable from either: a figure at one time *against* a figure at
another. The Dual Delay has two times and no way to place anything within them; the Multitap
places four arrivals but only inside one lap.

The obvious route to it is to open the one engine up — two times and eight taps on the
structure that already has two lines. That is exactly the shape ADR-0063 measured and
rejected, and growing the grid does not change the arithmetic: more rows of positions that
stop being positions is a worse grid, not a bigger one.

## Decision

The Mega Delay holds **two tap engines** rather than one wider one. Each engine is a
`StereoDelay` with its own time held across both its lines, its own four-tap grid, its own
medium and its own sweep. They run in parallel from the same feed, neither hearing the
other, and a per-engine level balances them.

Each grid is therefore unambiguous in exactly the way the Multitap's is, because each engine
is in exactly the Multitap's situation. The thing that is new is the pair.

`TapEngine` is the parameter group this rests on. The Multitap nests it without an id
prefix, so every control keeps the id it shipped with and saved patches still load; the Mega
nests two with prefixes `a` and `b`. The resolve (`tap_engine_setting`) and the panel
(`engine_line`, `engine_taps`, `engine_mod`, `engine_medium`) take one engine and are called
once by the Multitap and twice by the Mega. Nothing is a second copy.

## Consequences

**This is a duplicated signal path, which the project treats as a last resort.** The stance
in `docs/engineering-log.md` is "one structure where one structure will do", and ADR-0029
asks a second path to point at a structural obstruction rather than a convenience. The
obstruction here is ADR-0063's and it is measured; the alternative is not a simpler plugin
but a grid whose positions are not positions. That is the whole of the argument, and it is
worth stating plainly that it is an argument from obstruction and not from preference.

**The panel is large.** Two six-row grids stack to most of two thousand points tall. This
was expected rather than discovered, and it is the cost of showing both patterns at once;
putting one behind a tab would hide half of a patch whose point is the relationship between
the halves.

**A preset here has to need both engines.** One that silences an engine, or sets the two
alike, is a Multitap patch on a panel twice the size — and the Multitap's panel is half as
tall and its grid no less capable. `every_preset_needs_both_engines` keeps those out, in the
same spirit as the Dual Delay's `every_preset_actually_uses_both_lines`.

**Parallel, not in series.** A chain would make B a treatment of A's output rather than a
second figure, which is a different effect and one the host already provides by putting two
Multitaps in a row.
