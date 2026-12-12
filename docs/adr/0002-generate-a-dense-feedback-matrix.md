# ADR-0002: Generate a dense feedback matrix from two parameters

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · See ADR-0009

## Context

Given ADR-0001, `A` must be generated rather than exposed. The classical cheap choice is a
butterfly network computing a Hadamard mix in `n log n` adds.

## Decision

Build a dense `n x n` matrix when a parameter changes, and apply it as a dense
matrix-vector product once per sample.

## Alternatives

**A butterfly / Hadamard mix.** Two objections. It covers only power-of-two counts, and
`Mixer::new` takes any count up to `MAX_LINES` — 6, 10, 12 and 14 are tested, even though
R11 narrowed what the *plugin* offers to powers of two. The deciding objection is that a
butterfly gives one fixed mix, and scatter needs a continuous path from the identity to a
uniform one. A fixed structure cannot be a knob.

## Consequences

`n^2` multiply-adds per sample instead of `n log n` — 256 against 64 at 16 lines. Measured
later as 11 % of the network's cost, which is affordable; see ADR-0010 for where the rest
goes. The arithmetic was never the bottleneck, but it also did not vectorise for free:
ADR-0009 is the correction to an earlier claim here that a dense matvec "vectorises
perfectly".

## Evidence

`reverb-measure --bin matvec`.
