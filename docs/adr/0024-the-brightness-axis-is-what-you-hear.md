# ADR-0024: The region space's third axis is effective brightness, not in-loop damping

**Status** Accepted · **Date** 2026-12-12

## Context

Two earlier decisions were each right and together left a hole.

ADR-0006 held in-loop damping at or above 7 kHz, because damping inside the loop shortens
the HF decay, and what is still sounding after a second is then narrowband — and a
narrowband envelope fluctuates far more than a broadband one. It moved plain darkness to
the post low-pass, where it costs nothing. The presets followed: Hall went from 4 kHz of
loop damping to a 6 kHz post filter, and Cathedral to mild loop damping with a 2.2 kHz
post filter, measured throb falling from 17.0 % to 12.1 % at equal or greater darkness.

The region table did not follow. Its third axis was the in-loop damping cutoff, and the
Hall and Cathedral centres kept the pre-migration figures of 4 kHz and 2.5 kHz — Hall's
own preset still carries the comment "Was 4 kHz of loop damping, the darkest and so the
throbbiest". The tone macro spans 7–18 kHz, so those two centres were outside what the
controls could express.

Measured by sweeping the controls, seven of the nine landmarks were reachable. Hall's
closest approach was 1.009 and Cathedral's 1.857, where containment needs 1.0 or less.
Both misses were *entirely* the damping term: `log2(7000/4000)/0.8` is 1.0092 and
`log2(7000/2500)/0.8` is 1.8568, matching the measurements to four decimals, so the
density and size centres were already exactly reachable.

The region row and the map could therefore never name two of the nine landmarks, and the
Hall and Cathedral presets sat outside the regions they are named for.

## Decision

The axis is **effective brightness**: the lower of the in-loop damping cutoff and the post
low-pass, because the darker filter decides what is still audible. Build a `Coord` with
`Coord::new`, which takes both filters and does the `min`.

The centres do not move. In-loop spans 7–18 kHz and the post filter 1–20 kHz, so effective
brightness spans 1–18 kHz and every centre is inside it. With the presets exactly as they
ship, Hall lands at distance 0.731 and Cathedral at 0.231.

`Region::apply_to` returns the post low-pass the caller must apply, and is `#[must_use]`,
because an `Fdn` cannot hold a region's brightness by itself.

## Alternatives

**Express the axis in tone-macro units.** Rejected, though it was the first suggestion and
it sounds like the principled move — put the space in the units of the controls that
exist. It would bake the 7 kHz floor into the space and make Hall and Cathedral
unnameable *by construction*, turning the bug into the specification. The axis had the
wrong quantity, not the wrong units.

**Drop to two axes, density and tone.** Rejected on measurement. Plate sits at density
0.97 and Cathedral at 0.95; size tells them apart at 0.7 against 2.0, as it does Hall and
Chamber. Collapsing the axis would merge landmarks and break the falsifiability check the
module is built on.

**Fix the throb instead, so the loop can darken.** Rejected on measurement. Sweeping
modulation depth at Cathedral's settings moves throb from 17.9 % to 16.3 % at twice the
shipped maximum depth, non-monotonically — 0.35 ms reads 18.4 %, worse than no modulation.
Damping moves the same figure from 17.9 % to 8.0 %. Modulation smears modes; it cannot put
back bandwidth that damping removed, so neither R23 nor R24 buys back the dark end.

**Move the centres up into the reachable band.** Rejected. It would make Hall and
Cathedral brighter than any hall or cathedral, to work around a limit that only applies
inside the loop, when the darkness is available outside it.

## Consequences

Taking darkness outside the loop is not a compromise but strictly better on both axes:
2500 Hz in-loop alone measures 18.4 % throb at an HF share of 0.717, while 9000 in-loop
with a 2200 post filter measures 13.4 % at 0.509 — darker *and* smoother.

The `--regions` falsifiability check had to learn brightness. It compares echo density and
mixing time, both blind to a post filter, so with the dark end moved outside the loop Hall
and Cathedral measured as one region with two names. The signature now carries measured
brightness as well.

That measure, `hf_share`, is confounded: a tail's spectrum comes from the network as much
as from the filters, so it is not monotonic in cutoff — Slapback at 8 kHz reads 0.619
against Plex at 6 kHz reading 0.689. It is only ever asked to separate pairs already alike
in density and timing, which is the job it can do. Its threshold is load-bearing: Hall and
Cathedral differ by 0.076 against a 0.05 limit, so at the 0.08 used for the density axes
they would merge. Those two are genuinely close on the identity axes, and what separates
them most is the decay the check deliberately ignores.

What was missing all along was a reachability test. `--regions` checked that the landmarks
measure differently from one another, which says nothing about whether you can get to one.
A test now sweeps the controls and asserts every landmark is inside their reach.

## Evidence

`cargo test -p reverb-plugin every_region_is_reachable_with_the_controls` sweeps density,
size, tone and the post low-pass. `reverb-measure --bin measure -- --regions` reports the
brightness column and the distinctness check. `reverb-measure --bin throb` measures
envelope fluctuation against modulation depth, modulation rate and in-loop damping, and
compares darkness taken inside the loop against outside it.
