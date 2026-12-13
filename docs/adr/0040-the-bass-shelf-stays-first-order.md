# 0040. The bass shelf stays first order

Accepted.

## Context

R34 (was D3) observed that the first-order low shelf at a 400 Hz crossover delivers 1.82x
of a requested 2.0x at 125 Hz, and asked whether the gradient is limiting in practice and
whether a steeper shelf should be offered. The figure is correct and the filter is
behaving, so the question is entirely about whether the shortfall matters.

Measured at a 2 s request with 6 kHz damping, the achieved multiplier at 125 Hz against a
2.011 s baseline:

| requested | crossover 400 Hz | crossover 1600 Hz |
| --------- | ---------------- | ----------------- |
| 0.25x     | 0.375x           | 0.284x            |
| 2.0x      | 1.807x           | 1.964x            |
| 4.0x      | 3.197x           | 3.858x            |

## Decision

The shelf stays first order and no steeper option is offered. Four things decide it.

**The gradient is not a ceiling on the amount.** Raise the crossover and the stated
multiplier arrives: 1.96 of a requested 2.0, and 3.86 of 4.0. What a first-order shelf
costs is not depth but the sharpness of the boundary — the two controls are coupled, and
the amount is already reachable with the controls that exist.

**The original diagnosis has the geometry backwards.** "Well below the crossover" is where
the shelf does deliver its full gain. At a 400 Hz crossover, 125 Hz is 1.7 octaves down,
which is *inside* a first-order transition rather than below it, because that transition
spans several octaves. The partial reading is the near field of the knee, not the
asymptote.

**Nothing shows the figure to anyone.** The shelf is driven only by `ToneSpine`; there is
no user-facing bass-multiply or crossover parameter in the plugin. The multiplier is an
internal spine coordinate, tuned against the resulting tail rather than against its own
nominal value, so there is no label for the shortfall to falsify. In the range actually
shipped the warm end asks 1.8x at 240 Hz and delivers 1.52x at 125 Hz, and the even end
asks 0.9x at 450 Hz and delivers 0.900x — exact, because a multiplier near unity needs
almost no shelf gain and the gradient has nothing to erode.

**A steeper shelf would risk the guarantee that makes the control safe.** The shelf sits
*inside* the feedback loop, and `set_bass_multiply`'s stability argument is one line: total
low-frequency loop gain is `g^(1/m)`, below unity for any positive `m` whenever `g` is. It
holds because the shelf's gain is bounded and monotonic. A second-order shelf with any
resonance near the knee puts loop gain above the calibrated per-pass value in a narrow
band, which is precisely what the calibration protects. This is the in-loop analogue of
ADR-0006's damping floor: a filter in the loop is not free to have whatever response is
convenient.

## Consequences

If a deeper low-frequency rise is ever wanted, there are three octaves of unused range
between the shipped 1.8x and the 4.0x clamp, plus the crossover, before the gradient
becomes the binding constraint. Reach for those first; the filter order is the last thing
to change, not the first.

Measuring any of this needs a capture that outlasts the band being fitted. The tool's
default was `t60 * 2`, which truncates exactly when bass multiply is up: at 4.0x the 125 Hz
band read 6.02 s on a 4 s capture against 6.43 s on a long one, and 6.89 s against 7.76 s
with the crossover raised. `measure` now scales its default capture by the multiplier. Two
of the figures in this record would have been a ninth low without that fix.
