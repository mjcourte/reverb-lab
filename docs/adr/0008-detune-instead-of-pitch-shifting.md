# ADR-0008: Offer a few cents of detune instead of a pitch shifter

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

A detune effect and a pitch shifter are the same mechanism — read a delay line at a rate
different from the write — and are not the same engineering problem.

## Decision

Offer a few cents of detune, opposite on each side, and not a pitch shifter.

## Alternatives

**A real pitch shifter.** The read pointer drifts and must be spliced back periodically,
and the splice is a discontinuity. Its rate is

```
interval = window / |1 - ratio|
```

At nine cents the ratio is 1.0052, so the splice is about 190 times rarer than at an
octave — a figure that depends only on the detune, not on the window. Micropitch is
tractable for exactly that reason, and a shimmer (backlog S4) is not a bigger number on
the same control: it is where the artefact this design hides becomes the entire problem.

**An equal-power crossfade.** Wrong here. The two taps carry the *same* signal half a
window apart, so they are strongly correlated and their amplitudes add rather than their
powers: `sin² + cos² = 1` is flat, while `sin`/`cos` bulges 3 dB mid-crossfade. At
multi-second intervals that is a slow swell, which is more obvious than a wobble, not less.

**One shared phase, inverted, for the two sides.** Measured wrong: at 40 cents the
downward side came out at −40.90 against −40.00 asked. The downward rate is the
*reciprocal* of the upward one, `1/r`, not its mirror `2−r`; the two agree to first order
and then diverge. The sides now run independent phases.

## Consequences

The block is cheap and artefact-free in its intended range, and useless outside it. The
50 ms window and 50 cent ceiling are what keep the splice rare; raising either forfeits
the argument above.

## Evidence

`reverb-measure --bin cents` measures detune to within 0.053 cents from 1 to 50 cents.
The `ridge` bin exists because zero crossings are the wrong instrument for a two-tap
shifter — the tap-phase gap moves where the summed waveform crosses zero without moving
where its energy sits.
