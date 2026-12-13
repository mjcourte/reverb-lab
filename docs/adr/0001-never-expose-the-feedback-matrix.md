# ADR-0001: Expose the input and output vectors, never the feedback matrix

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · **Amended** 2026-12-13 (R22)

## Context

An FDN has three pieces of routing — the input vector `b`, the feedback matrix `A`, and
the output vector `c` — and a plugin has to decide which of them a user may touch.

The three are not equally visible in the code, and the vocabulary follows the decision
rather than the maths. `A` is a type: `Mixer`, with a `Topology` enum naming its settings.
`b` and `c` are per-line gain arrays inside `Fdn`, assembled in the `process` loop and
owned by nothing. **"Topology" in this project means `A` and nothing else** — a reader
tracing the FDN will find three distributors and only one of them under that name.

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

### `b` and `c` are unconstrained, not independent

*Amended after R22.* The per-sample argument above is sound, and it is not what went
wrong. What it does not say is that `b` and `c` are derived from shared state, and that
some of that state belongs to `A`:

* Per-line pan is `c`, and `b` reads the same pan values. Input stereo placement is
  `placed_i = mid - side * pan_i`, so where a line sits in the output image also decides
  what it is given — `b` is an n×2 matrix, not a column.
* Input focus feeds one line per ring, so the shape of `b` depends on `A`'s group count.
  Pan assignment and the input vector are therefore both recomputed whenever the topology
  changes, not only when their own controls move.

So `A`'s structure propagates into `b` and `c` even though both sit outside the loop. The
failure this permits is not instability — that half of the decision holds — it is a
routing that starves or cancels. R22 was exactly that: with the rings collapsed onto
opposite sides and the input placed by pan, the one focused line sat where its own
placement term cancelled it, and the documented dual-mono setting emitted nothing at all.
The engineering log entry "The documented feature produced silence, and it was filed as a
skew" carries the measurement and why the ticket mis-read it as a pan problem.

The boundary this record draws is therefore narrower than it reads. Freedom in `b` and `c`
is freedom from the *stability* analysis, not freedom from analysis. They still need a
test that signal comes out, because nothing in the orthogonality argument covers them.

## Evidence

`every_line_count_and_scatter_is_orthogonal` checks `A A^T` against the identity at every
line count and scatter setting. Freeze relies on this: the held energy neither grows nor
dies only because `A` is orthogonal at every setting, not just at the corners.

For the amendment, `focus_feeds_one_line_per_ring_and_keeps_the_energy` pins the shape of
`b` against the group count, and it has to set focus *before* the topology — the other
ordering recomputes the vector anyway and cannot see a stale one.
`full_separation_collapses_each_ring_onto_one_pan` is the cautionary one: it checks that
the pans land where dual mono needs them, they always did, and it passed for as long as
the feature emitted silence. `a_dual_mono_tail_passes_one_side_through_its_own_ring` is
the test that asserts audio.
