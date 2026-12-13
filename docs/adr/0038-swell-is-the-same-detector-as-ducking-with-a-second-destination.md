# 0038. Swell is the same detector as ducking, with a second destination

Accepted.

## Context

R26 asked for an envelope follower on the input driving "feedback or pre-delay", to give
a swelling attack rather than an immediate one. R47 had just put an envelope follower on
the input to drive the wet level (ADR-0037). The question was whether this is a second
feature or the same one.

## Decision

Same detector, second destination. `dynamics` owns one follower, one threshold and one
release, and produces two outputs: a gain on the wet, and a scale on the decay.

They are genuinely two effects and the module header says how to tell them apart —
ducking moves the level and leaves the tail alone, swell moves the tail and leaves the
level alone — but they ask the input exactly the same question, and asking it twice would
mean two thresholds and two releases for one judgement about when the source is playing.
`ducking_moves_level_without_the_decay_and_swell_the_reverse` is what keeps the two
separable; without it, folding either law into the other would still pass every other test
in the module, because each of those sets one control and leaves the other at zero.

**It drives the decay, not the pre-delay.** R26 offered both. Pre-delay is a read position
in a delay line, so moving it while audio is flowing is a Doppler shift: an envelope-driven
pre-delay would retune the reverb on every transient. Driving decay has no such artefact,
and it is also the effect actually described — a tail that opens out after the note, rather
than one that arrives late.

It is set per block, like matrix modulation, because `set_t60` recomputes every line's
gain and a swell is orders of magnitude slower than a block.

**The control is called Swell, not Bloom.** `regions` already has a landmark named Bloom —
"sparse early, dense late: the wash arrives after the first echoes" — and the editor shows
the region map and this panel at the same time. That landmark is a fixed shape in the
density space, reachable by moving Density and Size; this is an envelope following the
input, and no coordinate corresponds to it. One word for both would invite exactly the
wrong inference.

## Consequences

Threshold and Release are shared, so the two effects recover together. If play-testing
wants them apart, splitting the release is the cheap half and the detector would still be
shared; nothing here is built on them being one number.

The decay scale is floored at `MIN_DECAY_SCALE`. A decay of zero is not a reverb with a
short tail, it is no reverb: the network stops ringing and the swell has nothing to open
out into.

Swell's span over the threshold is a fixed constant where ducking's is its own Amount.
Ducking can borrow its amount as the span because both are levels in decibels; swell's
amount is a proportion of the decay, which is not a distance above a threshold and so
cannot also be one.
