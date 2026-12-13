# ADR-0027: Asynchronous per-line modulation rates change nothing measurable

## Status

Accepted: not implemented, and this is the record of why.

## Context

The line modulation is one oscillator read at sixteen phase offsets, so every line sweeps
at the same rate. Several slow oscillators at slightly different rates is the standard
answer to that, and it is a few lines of code.

The design document argued against it on principle: what decorrelation needs is independent
*phase*, not independent *rate*, and independent rates matter only when the goal is
genuinely incoherent wobble, as on tape. That was reasoning, not evidence, and the
`ringing` tool measures exactly what the change should improve — so it was testable.

A prototype gave each line its own oscillator, with rates spread symmetrically about the
requested one by a single `spread` control. At spread 0 it reproduced the shipped figures
exactly, so the comparison was fair.

At the first operating point tried — small, bright, dense — it looked like a clear win:
peakiness 33.2 % against 27.0 %, better than the 29.6 % of an ideally diffuse reference.

It was not a win. It was one draw against another.

## Decision

Do not implement it. Averaged over seven nearby sizes, each of which moves every prime
delay length and so gives an independent mode layout, every difference falls inside the
measurement's own scatter:

```text
 operating point     spread 0.0      spread 0.3    difference
 plate-ish          30.7 +/- 4.1   29.0 +/- 2.7      -1.6
 hall, dark         24.8 +/- 2.2   24.5 +/- 2.1      -0.3
 cathedral          19.8 +/- 3.1   20.6 +/- 2.2      +0.8
 room               39.1 +/- 4.2   38.8 +/- 4.4      -0.3
```

The apparent six-point win at the first point shrank to 1.6 against a scatter of 3.4. The
33.2 % was a high draw and the 27.0 % a low one, from the same distribution.

So the design document was right, and now has measurement behind it rather than an
argument.

## Consequences

The line modulation stays as it is: one oscillator, sixteen phases.

**The tool that nearly sold the change is the thing that got fixed.** `ringing` printed
single captures, and a single capture of this metric moves about four points for no change
in setting. It now averages over several sizes and prints the scatter beside every figure,
and its "as shipped" line reads the spine instead of carrying a hand-written depth that
had gone stale by a factor of thirteen. One figure quoted from it elsewhere — the 29.9 %
in `MAX_MOD_DEPTH_MS`'s own docs — was likewise a single draw, and now carries its
scatter.

Averaging also showed what single draws had hidden, and it is the more useful result:
modulation depth does not merely lower peakiness, it collapses the scatter. From no
modulation to 0.7 ms, peakiness goes 46.1 +/- 13.7 to 28.0 +/- 1.1. Unmodulated, how
smooth the tail is depends on where the modes happen to fall; modulated, every layout
reads the same. That is a stronger statement than the one this ADR set out to test, and
R54 carries the depth question it raises.

A null result is worth a record. Without one, "sixteen LFOs at slightly different rates"
is an obvious improvement that anyone would reach for again, and the first operating point
anybody tries may well tell them it worked.
