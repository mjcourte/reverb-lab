# ADR-0010: Defer SIMD across delay lines until its cost is justified

**Status** Deferred · **Date** 2026-12-12 · Reframes backlog P1

## Context

P1 proposed a block-processed SIMD FDN, quoting roughly 231 ns per sample at 16 lines and
naming "the block-transpose pattern" as the route. Both the framing and the figure needed
checking before any work started.

## Decision

Do not do it yet. Record why, and correct the framing.

## Alternatives

**A block transpose.** Does not apply. That pattern vectorises across *time*, and an FDN
is a feedback network: sample *k+1* does not exist until sample *k* has been mixed and
written back. The parallelism an FDN has is across *lines*.

**Assume it is memory-bound and abandon it.** Tested and false, which is the reason this
ADR exists rather than a rejection. Scaling every delay by 8x — the same arithmetic over
eight times the memory — costs about a tenth more time. Every read and write head advances
one sample per sample, so these are sixteen *linear* streams, the pattern hardware
prefetchers are built for. Footprint is nearly irrelevant; access order is what matters.

## Consequences

What remains is dependency-chain latency: a delay read, a damping pole, a shelf and four
allpasses in series, each waiting on the one before. Four lanes carrying four independent
lines is the right answer to that, so the idea is sound — better motivated than when P1
was written, not worse.

The cost is the obstacle. It needs the per-line state turned inside out, one array per
filter over lines rather than one filter per line, and the delay buffers interleaved so a
lane's samples are contiguous. `wide` is the crate for it: portable `f32x4`/`f32x8` on
stable, `no_std` by default. That is a deep change to `DelayLine` and the FDN's core loop,
for about 1.5 % of a core becoming perhaps 1 %.

Revisit if the plugin is ever run at many instances, or if line counts above 16 are wanted.

## Evidence

The `matvec` bin's appendix measures the breakdown: the matrix is 11 % of the network, the
fit is about 29 ns fixed plus 16 ns a line, and the size sweep is what shows it is not
memory-bound. Supersedes P1's 231 ns figure, which predates four diffusers per line.
