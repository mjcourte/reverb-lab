# ADR-0006: Keep in-loop damping above 7 kHz so the tail does not throb

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

Users reported certain dark presets as "throbbing". The three settings involved — loop
damping, bass multiply, its crossover — are not independent in practice and answer one
question between them: does the tail darken, and does the bottom hang over?

## Decision

One tone axis, warm at 0 to even at 1, fitted through what the presets already asked for so
the landmarks keep their character. Loop damping stops at 7 kHz and never goes below.

## Alternatives

**Let the dark end go darker.** This is the decision. Damping inside the feedback loop
shortens the HF decay, so what is still sounding after a second is narrowband — and a
narrowband envelope fluctuates far more than a broadband one, because a short window of it
holds fewer independent samples. Heavy loop damping *is* how a tail comes to throb, and the
presets that reached for it were exactly the ones reported.

**Fold brightness into the same control.** Rejected. Darkness taken outside the loop costs
nothing: a post filter changes timbre and leaves the decaying band as wide as it was. So
tone shapes the decay's colour and the post low-pass handles plain brightness. Two
different things, which is why they stay two controls.

## Consequences

The dark end looks timid for a control named for darkness, and that is the point. Every leg
is geometric, because all three quantities are ratios: a factor matters, an offset does not.

## Evidence

`reverb-measure --bin throb` measures envelope fluctuation against in-loop damping and
post-filter cutoff.
