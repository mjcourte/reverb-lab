# ADR-0003: Interpolate the mixing matrix along a geodesic, using a matrix exponential

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

Scatter has to move continuously from the identity to a well-mixed matrix while staying
orthogonal the whole way, or ADR-0001's stability guarantee fails somewhere in the middle.

## Decision

For skew-symmetric `K`, use `exp(sK)`, followed by a Gram-Schmidt pass.

`exp(sK)` is orthogonal for every `s`, equals the identity at `s = 0`, keeps determinant
+1 throughout, and passes no singularity. Gram-Schmidt afterwards makes orthogonality
exact regardless of where the series is truncated.

## Alternatives

Three were built and measured. **Their figures cannot be reproduced — the code is gone —
so they are recorded here or lost.**

**All pairs rotated by one shared angle.** Mixes badly. Lexicographic order puts line 0
through `n-1` consecutive rotations before line 1 is touched, so early lines dominate: at
8 lines the strongest path carried 57x the weakest.

**All pairs rotated by fixed pseudo-random angles.** Better, still not uniform. One sweep
cannot reach a uniform orthogonal matrix however the angles are chosen, because the last
rotations applied dominate the result. Measured 21x at 4 lines, with one entry at 0.94 —
nearly a permutation rather than a mix.

**Gram-Schmidt of `(1-s)I + sT`** toward a uniform target `T`. Fragile: singular near
`s = 0.5` whenever `T` has an eigenvalue near −1, which a uniformly distributed `T`
generally does.

## Consequences

Determinant +1 throughout is what forces ADR-0004: a plain even cycle has determinant −1
and so lies in the other component of `O(n)`, which no continuous path from the identity
reaches.

## Evidence

`reverb-measure --bin topology` computes the reachability table.
