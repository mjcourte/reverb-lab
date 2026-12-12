# ADR-0012: Treat a single measurement method as a hypothesis, not a result

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

This project decides design questions by measurement, which makes the measurement itself
the weakest link. Five times a measurement answered confidently and wrongly, and in every
case the error was the instrument rather than the arithmetic.

## Decision

A figure from one method is a hypothesis. Before it decides anything, either a second
method must agree or the first must be validated against a case whose answer is known
analytically.

## The five cases

Recorded because the code that produced the wrong readings is gone, and because each
failure mode is a shape that recurs rather than a one-off slip.

**Measuring the signal instead of the noise.** Band-splitting a tail to find quantisation
noise read the same figure for a clean 24-bit path as for 8 bits: a one-pole at 2 kHz
leaves most of a 1 kHz tone in its own residual. The "noise" was the tone.

**A metric that cannot separate two effects.** Subtracting a clean run then scored the
*better* anti-alias filter worse, because a steeper filter legitimately darkens the tail
and the metric could not tell darkening from added noise. Only isolating aliasing with a
single tone above the fold point answered the question asked — the one measurement a
steeper filter cannot win by removing more signal.

**The loudest thing is the thing you already knew about.** Hunting the Lo-Fi whistle by
taking the loudest bin in the quiet window reported the tail, because the loudest thing in
a decaying tail is the tail. The search has to start above the signal.

**The wrong statistic for a decaying process.** Ring pan skew was scored by mean pan, but
the walk decays, so whatever it visits first is loudest and a mean hides it. Rendering the
impulse response found the symptom immediately: +0.498 right-heavy under input focus.

**Testing a state the code cannot reach.** An earlier ring-pan fix addressed a bug found
by calling `ring_pan` with a raw group count that `effective_groups` never produces. It
fixed nothing observable. A test that bypasses the real path proves nothing about it.

## Consequences

`reverb-measure` keeps methods that have been superseded, because the agreement between
two is the evidence. M2's instantaneous-frequency ridge was built rather than declaring
M3's zero-crossing count sufficient, and it earned that by overturning M3's reading of the
110 Hz case: the mean pitch was right and the tap gap was biasing the crossing count. M3
is accurate to thousandths of a cent on a clean tone and is still the wrong instrument for
a two-tap shifter's output.

Validation against analytic cases is the other half. M1 was checked exactly against a pure
delay and against the analytic mean of a Schroeder allpass cascade — and a claim in it had
to be retracted between writing it and reading its output, because a Schroeder allpass is
flat in **magnitude**, not in group delay. The swing is the diffusion.

## Evidence

The fold test that settled the digital-character question, with the one-pole it replaced:

```
  factor   input    folds to    one pole    Butterworth   gain
       2    17280       6720         -4.1         -27.1    23.0
       3    11520       4480         -5.0         -17.9    12.9
       4     8640       3360         -5.5         -16.0    10.5
       8     4320       1680         -5.9         -14.5     8.6
```

The one-pole gave 4-6 dB, so most of what was audible as "bit reduction noise" was folded
content recirculating in the loop. Quantisation noise does rise against a decaying tail,
and that part was the effect working as intended.
