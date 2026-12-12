# ADR-0026: The rotation angle that mixes best depends on the line count

## Status

Accepted.

## Context

`Topology::Scatter` claims identity at 0 and full all-to-all mixing at 1. The second half
was false.

The matrix is `exp(theta K)` for a fixed random skew generator `K`, scaled so that
`scatter = 1` gave a mean rotation of `TARGET_ANGLE`, which was `pi/2` for every line
count. The comment beside it said it had been "tuned for mixing uniformity by
`scatter_is_well_mixed_at_full`". No test of that name existed anywhere in the tree.

A rotation of `pi/2` in a plane is not a mix. It is a signed permutation: it carries
energy from one line to another instead of spreading it across them. At four lines the
matrix at full scatter had one entry of 0.952 per row and the rest near zero.

Measured as mean effective fan-out — `1/sum(a^4)` on a unit-norm row, which reads 1 for a
permutation and `n` for all-to-all — mixing peaked partway along the control and fell
back towards unmixed:

```text
 4 lines    scatter   0.0   0.2   0.4   0.6   0.8   1.0
            fan-out  1.00  1.22  2.04  2.70  1.76  1.21
```

So turning scatter up past about two thirds made the network mix *less*, worst where
there were fewest lines to mix.

## Decision

Replace the single angle with `BEST_ANGLE`, a measured angle per line count, so that
`scatter = 1` is the best mixing that line count can do. Fan-out then rises with the
control and is maximal at full scatter for every count from 2 to 16.

Table the angle rather than deriving it: the optimum moves with the line count in a way
the `sqrt(n-1)` normalisation does not capture, from `0.285 pi` at 4 lines to `0.387 pi`
at 16. It is specific to `GENERATOR_SEED`.

Own the table by testing the property, not the figures.
`mixing_rises_to_a_maximum_at_full_scatter` asserts that fan-out never falls as scatter
rises and that nothing beats full scatter, which no entry can be moved without breaking.
`two_lines_mix_as_well_as_two_lines_can` anchors it against an analytic answer: one plane
has a known best, 45 degrees, where both entries are `1/sqrt(2)` and fan-out is exactly 2.
It read 1.000 before, the rotation having become a swap.

## Consequences

Scatter now means what its documentation says. The gain is largest where the old
behaviour was worst: fan-out at full scatter doubles at 2 lines and goes 1.21 to 2.73 at 4.

**Echo density does not follow it all the way at small line counts.** The two objectives
agree to within 2 % at 8 and 16 lines and part company below that: at 4 lines echo density
peaks near 0.70 and reads 0.31 at full, against a 0.44 peak. That is much better than the
0.09 it read before, and at four lines nothing makes a tail diffuse anyway. Fan-out is the
basis because it is a property of the matrix, the thing scatter controls — exact, cheap to
re-derive in a test, and independent of size, damping, diffusion and sample rate, none of
which echo density is.

The landmark regions barely move, because the density spine brings diffusion with it and a
diffused tail is already mixed: of the nine, only Chamber's mixing time changes at all, 78
to 72 ms. All nine remain measurably distinct. The audible change is concentrated where
diffusion is low — the delay end of the continuum, and any setup whose line count has been
capped by hand.

Changing `GENERATOR_SEED` now invalidates the table. The tests would fail rather than the
mixing quietly degrading.
