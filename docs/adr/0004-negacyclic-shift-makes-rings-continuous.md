# ADR-0004: Make ring routing a continuous control, using a negacyclic shift

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · Follows ADR-0003

## Context

A ping-pong is a cyclic permutation of the lines. ADR-0003 keeps determinant +1
throughout, and the plain cycle over an even line count has determinant `(-1)^(m-1)` = −1,
so it sits outside `SO(m)`. The obstruction is topological, not a failure to find a
cleverer interpolation: **no continuous energy-preserving path to it from the identity
exists.**

## Decision

Use the negacyclic shift — the last line returns to the first with inverted polarity — for
even ring lengths, and the plain cycle for odd ones. Its determinant is +1 for even `m` and
its eigenvalues are the `m`-th roots of −1, none of which is −1 itself, so every eigenvalue
sits in a conjugate pair and a real fractional power exists.

## Alternatives

**A ring as a separate mode.** What the code did before, and still does for `Topology::PingPong`,
which exists precisely because the plain even cycle is unreachable. Keeping only that would
make ring amount a switch rather than a control.

**Accept the plain even cycle and give up continuity.** The trade is explicit: the plain
even cycle *or* a continuous control, not both.

## Consequences

Full ring amount inverts polarity once per lap at even ring lengths. That is a real change
of sound, not a rounding artefact, and it is audible at two lines — where it happens to
help, breaking the period-two symmetry that makes short rings ring. At sixteen lines
damping and diffusion have smeared the signal long before the lap completes.

Narrower than it first looks: a shift-by-`k` permutation has `gcd(k, n)` disjoint cycles
and determinant `(-1)^(n - gcd(k, n))`, so half are continuously reachable — on 16 lines,
shifts by 2, 4, 6, 8, 10, 12 and 14. An earlier version of this reasoning overstated the
obstruction as covering all of them.

## Evidence

`reverb-measure --bin topology` for the computed table. The derivation of the fractional
power is in `cycle_power`'s doc comment, which is an equation and stays there.
