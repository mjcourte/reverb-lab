# ADR-0009: Dispatch the mixer's matrix-vector product to const-generic code

**Status** Accepted · **Date** 2026-12-12 · Closes backlog R13

## Context

`Mixer::apply` is a dense `y = A x` over up to 16 lines, evaluated once per sample — 256
multiply-adds at full width. The backlog proposed replacing the hand-rolled loop with
`glam`, on the reasoning that a well-optimised library would be faster and certainly less
code.

## Decision

Keep the hand-rolled product, but dispatch once per sample on the line count to a
`const`-generic body so both loop bounds are compile-time constants.

## Alternatives

**`glam`.** Cannot express the problem: it stops at `Mat4` and this is up to 16x16, so it
could only be a 4x4 block decomposition — more code, which was the argument against the
status quo.

**A fixed 16x16 loop, zero-padded.** Wins at 16 lines and loses badly below, because four
lines then pay for 256 multiply-adds instead of 16. Measured 3x slower at four lines.

**Four-wide manual chunking.** No better than the const-generic form and harder to read.

**Fixing only the row bound.** Changed nothing measurable — 70.29 ns against 70.44. This
is the finding that mattered: the *inner* bound was the whole obstruction, because a
runtime trip count stops LLVM unrolling and vectorising the inner product. The cost was
never the arithmetic.

## Consequences

Faster at every line count — roughly 2.8x at four lines, 1.9x at eight, 1.8x at sixteen —
with no new dependency. Five instantiations cover every reachable count because line
counts are powers of two (R11); the fallback arm is unreachable and deliberately slow
rather than wrong.

The shape is load-bearing and fragile to tidying. Folding the match back into one loop
over `self.n` silently restores the original cost.

## Evidence

`reverb-measure --bin matvec` keeps every variant, including the losers, and re-measures
on demand.
