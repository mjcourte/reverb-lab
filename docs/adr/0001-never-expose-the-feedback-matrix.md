# ADR-0001: Expose the input and output vectors, never the feedback matrix

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

An FDN has three pieces of routing — the input vector `b`, the feedback matrix `A`, and
the output vector `c` — and a plugin has to decide which of them a user may touch.

## Decision

Expose `b` and `c` freely. Never expose `A` element-wise; generate it from two parameters.

## Alternatives

**Treat all three alike.** The asymmetry is not a matter of taste. `b` and `c` are applied
once, so any values at all are stable: they can change level and imaging and nothing else.
`A` is applied on every pass, so after *k* passes the signal has been multiplied by `A^k`
and its eigenvalues raised to the *k*-th power. Any eigenvalue above unity diverges; any
below adds decay nobody asked for. A single editable cell is enough to do either.

## Consequences

Per-line pan lives in `c` and is therefore unconstrained — continuous, per line, no limits.
It is a readout, not part of the loop, and panning a line cannot affect its decay or the
network's stability.

A per-line feedback row is `A`, so it is not offered. What the user gets instead is the
scatter axis of ADR-0003, which is constrained to stay orthogonal.

## Evidence

`every_line_count_and_scatter_is_orthogonal` checks `A A^T` against the identity at every
line count and scatter setting. Freeze relies on this: the held energy neither grows nor
dies only because `A` is orthogonal at every setting, not just at the corners.
