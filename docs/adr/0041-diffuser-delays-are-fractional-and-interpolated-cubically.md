# 0041. Diffuser delays are fractional and interpolated cubically

Accepted.

## Context

R19 measured the density macro's zippering one target at a time and found that the two
diffusion targets stepped because `update_timing` and `update_input_diffusers` both ended
in `set_delay(scaled as usize)`. Every allpass delay truncated to a whole sample and
re-landed as the macro swept it. The step heights were rate-independent — sweeping sixteen
times slower left them within a few per cent — so no smoother could have helped: a
quantised step is the same height however slowly the control approaches it.

Fixing the delays alone fixed only the input chain, from 14.21 % of output RMS to 2.23 %.
The per-line chain did not move, because `recompute_gains` computed the per-pass decay gain
from `line.loop_length as usize`. The loop length is fractional once the diffuser delays
inside it are, and rounding it made the gain jump every time the loop crossed a whole
sample. Measured by the test that now guards it, the gain held still across 1337 of 2000
steps of a diffusion sweep and then jumped — two thirds of the control quantised.

## Decision

`Allpass::delay` is an `f32`, read with `DelayLine::tap_cubic`, and `feedback_gain` takes a
fractional length.

**Cubic, not linear.** Linear interpolation's fractional-delay filter nulls at Nyquist as
the fraction passes half a sample, and these allpasses sit *inside* the feedback loop, so
the loss compounds every pass. Measured: linear took the 8 kHz band from 0.959 s to
0.808 s, a sixth of the decay at the top, against cubic's 0.940 s. The tail audibly
darkens. `tap_lerp`'s own documentation says not to use it for a delay that is swept and
heard, and that is this case.

**A whole delay still reads with one tap.** `tap_cubic` is exact at integer delays, so the
integer branch in `Allpass::read` is an optimisation rather than a different answer. It
keeps an untouched network bit-for-bit identical to what it measured before this record.

**The cost is accepted.** The FDN went from 302.64 to 584.01 ns/sample with denormal
flushing on — 1.93x, or 2.8 % of one core at 48 kHz against 1.5 %. Doubling a small number
to make the project's main macro usable while moving is the right trade; a four-tap read in
64 per-line and 16 input allpasses is where it goes.

## Consequences

The zipper is not gone, but it has changed kind, which is what matters. The residual is now
rate-dependent: line diffusion's boundaries over 1 % of RMS fell from 2847 to 51 on a
sixteen-second sweep while the one-second sweep barely moved. Being rate-dependent means a
smoother would now work, where before it would not have. R19 carries what is left.

Early echo density rose slightly everywhere, because the loop length the decay gain is
calibrated against is now the loop the signal actually travels, and because the diffusers
smear a little more when they are not rounded. The landmark readings moved with it —
Ambience from 0.608 to 0.685, Plate from 0.960 to 0.978 — and that was enough to change
which pair `--regions` flags, from Room with Hall to Ambience with Hall. R79 records that,
and treats a flagged pair that a small DSP change can swap as further evidence that the
distinctness measure is blind rather than that the landmarks are wrong.

Brightness readings fell by about 0.02 across the landmarks, which is the interpolator's
own high-frequency loss showing up where it should: 0.8 % at 6 kHz, compounding in the loop.
