# ADR-0014: Decimation needs a reconstruction filter, not only anti-aliasing

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · Was backlog R17

## Context

The Lo-Fi Digital preset had an audible whistle in the quiet part of its tail, reported
twice from dogfooding. The sample-rate reduction already had an anti-alias filter in front
of it, so the obvious diagnosis was that the filter was too gentle.

## Decision

A sample-and-hold needs a filter **before** it and a reconstruction filter **after** it.
Only the first half had been built.

## Alternatives

**A steeper anti-alias filter.** Could never have worked, and this is the insight worth
keeping: a zero-order hold puts images of the signal at every multiple of the hold rate,
and **those images do not exist until the hold creates them.** No filter in front can
remove them. The whistle was the first image, at `fs / factor` — 15.4 kHz at the preset's
downsample of 3.03.

**Assuming it was aliasing or the filter corner.** Both sit at half that frequency, so the
measured peak ruled them out rather than argument doing it.

## Consequences

A real converter chain has both filters, so the block now matches one. This also fixes the
block's order, which is load-bearing: anti-alias, hold, reconstruct — see ADR-0007.

`the_hold_holds_for_as_long_as_it_says` had to be retired. Reconstruction smooths the
staircase away, as it does in a real sampler, so run lengths are no longer observable at
the output. It was replaced by a test of the image itself, now 70-77 dB down.

## Evidence

`reverb-measure --bin lofi`.

```
  peak above 4 kHz     before      after
  frequency            15404 Hz    4963 Hz
  level                -104.0 dB   -125.0 dB
  relative to tail      -32.0 dB    -52.6 dB
```

Finding it took three attempts; see ADR-0012 for why the first two reported nothing.
