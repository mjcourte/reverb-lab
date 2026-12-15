# ADR-0060: A tank is bookended by one block in two placements, not by two stages

**Status** Accepted · **Date** 2026-12-15 · See ADR-0007, ADR-0022, ADR-0058

## Context

ADR-0058 added `Tube` and `SolidState` to the character axis and closed by recording what
the question had actually been about and what that record did *not* build: the pair of gain
stages that bookend a reverb tank in a guitar amp. A spring reverb there is not reached
directly. One stage drives the input transducer, and a second reads the output pickup. The
reverb path in this instrument had no amplifier of any kind — the character blocks reach the
delay only — so this was not a wiring job.

ADR-0058 left one question for whoever built it: **is the pair one block in two positions or
genuinely two blocks?** It also said the answer had to come from a measurement of what the
recovery stage does to a tail that the driver cannot do to the input.

## Decision

One block in two placements. The pair is two instances of [`Valve`] — the same device, at
the same drive — one immediately before the network and one immediately after it, and the
placement is the whole of the difference. The amplifier chosen and how hard it is run are
one setting each, applied to both stages, because one gain control in an amplifier raises
the whole reverb circuit's working level.

It lives in `instrument/tank.rs` rather than with the components. An arrangement of parts
around a particular structure is not a part, and this one names a guitar amplifier, so it
belongs in the one tier allowed to name an instrument (ADR-0054).

## The measurement that settles it

`cargo run --release -p dsp-measure --bin tank`, a 400 Hz burst into a 2 s reverb, read down
the tail that follows. The observable is the third harmonic relative to the fundamental in
the same window, against the tail's own level.

**In steady state the two placements cannot be told apart.** Mid-burst, Tube at full drive:

| | H2 dBc | H3 dBc |
| --- | --- | --- |
| bypassed | −62.0 | −67.3 |
| driver only | −15.9 | −33.6 |
| recovery only | −9.6 | −32.0 |

Within 2 dB of each other on the third, 45 dB above the bypassed floor. A nonlinearity in
front of a nearly linear network and the same one behind it make the same amount of
distortion. Had the question been asked this way, the answer would have been that the two
placements are the same effect, and that is the trap.

**In the decay they are opposite.** The slope is dB of harmonic ratio per dB the tail falls,
by least squares over sixty readings a column:

| drive | driver | recovery | gap |
| --- | --- | --- | --- |
| 0.25 | −0.39 | +1.14 | 1.53 |
| 0.40 | −0.39 | +1.17 | 1.56 |
| 0.55 | −0.38 | +1.19 | 1.57 |
| 0.70 | −0.38 | +1.14 | 1.52 |
| 0.85 | −0.38 | +0.95 | 1.33 |
| 1.00 | −0.38 | +0.70 | 1.07 |

The driver's figure is **the network's own and not the stage's**. A harmonic made at the
input reaches a probe through the network's response at 1200 Hz while its fundamental
arrives through the response at 400 Hz, and those decay at slightly different rates; −0.38 is
what that costs. The driver sits on that baseline at every drive and for either device,
which is what "its distortion is just more signal" means. The recovery stage departs from
the baseline by about 1.5 dB/dB, because a compressive stage makes distortion in proportion
to level and the tail is what it is given.

So the pair is two effects: one puts distortion *into* the reverb, where it is reverberated
and decays with everything else, and one makes distortion *out of* the reverb, where it
fades as the tail fades. Neither placement can imitate the other, and one block in two
positions is all it takes.

## Why no gain stage in front of either

A recovery stage amplifies a very small signal by a lot, which was the reason to expect one
would be needed to reach its own knee. Measured, the network's peak output *exceeds* its
peak input by between 1.4 and 10.3 dB depending on the mode layout, because modes sum. Both
stages see at least as much as drove the tank, so lowering the valve's threshold reaches the
signal without any input gain, and the ceiling stays at full scale rather than at `1/gain` —
which is the crushed-echo mistake ADR-0022 retracts.

Worth stating plainly, because it would otherwise look like a missing feature: a gain in
front with makeup behind would have been *safe* here in a way it is not in the delay. Neither
stage is inside the network's recirculation — the driver is the last thing before it and the
recovery stage the first thing after it — so a ceiling here cannot shorten the decay. The
reason there is no gain is that the measurement said none was needed, not that one would have
been dangerous.

## What the control's travel is worth

The gap narrows above about drive 0.7, and the cause is in the device rather than in the
arrangement. A valve's drive is a threshold coming down; at full drive the threshold reaches
zero, so the conduction term that moves the operating point is driven by the whole rectified
signal rather than by what exceeds a knee. A shift proportional to level is scale-invariant —
the same *relative* distortion at every level — so the stage stops linearising as the tail
decays.

This is a property of `Valve` as ADR-0058 built it, and it was harmless there: nothing on the
delay's character axis was ever asked to linearise as a signal faded. It is not harmless
here, and it is recorded rather than fixed, because a conduction floor would change all five
character devices and their measured table. The useful travel of this control is the lower
two thirds, which is where the default sits and which `--bin tank` tabulates.

## Measurements that lied first

Five, and each is a trap the next person would fall into.

1. **The driver was never in the chain.** The edit that was meant to place it matched
   nothing, so for an hour every reading of it was exactly a bypassed pair — the sound was
   plausible, the code read correctly, and the numbers were a lie.
   `each_tank_stage_is_wired_to_its_own_end_of_the_network` exists for this: it asserts that
   driver-only differs from bypassed, that recovery-only does, and that the two differ from
   each other, which also catches one stage being called in both places.
2. **One capture is not a measurement.** The per-probe ratio scatters by tens of dB between
   mode layouts, because the harmonic and its fundamental travel through independent
   responses. The first table read −30, −27, −48, −38, −36 dBc down a column that should
   have been flat. Six layouts, two tones and a regression over all sixty readings is what
   made the trend visible; this is ADR-0012's discipline and R23's cautionary tale again.
3. **The limiter was in the measurement.** `MAX_CEILING_DB` is 0 dBFS and cannot be lifted
   out of the way, so a bench with the wet path at unity measures the limiter too: the peak
   read exactly 1.000 at five of six sizes. Both stages sit ahead of Late Level, so trimming
   there is the way out.
4. **A hard-gated burst sets a floor.** Its edges are broadband, the network reverberates
   them, and that lands in the harmonic's bin: every column bottomed out near −55 dBc at
   once. Raised-cosine ends let the ratio keep falling.
5. **A single probe frequency cannot see rate-dependence**, which is the same mistake
   ADR-0057 records for tape's loop area, reached from a different direction.

## Alternatives

**Two independent drives.** Rejected for now. The driver's "reverberated fuzz" and the
recovery stage's "tail breaking up" are genuinely different sounds and a balance between
them is defensible, but one control is the minimum that delivers the pair, and the
measurement above deliberately drives each alone to keep the claim clean. The ratio between
the two is one constant if a second control is ever wanted.

**Noise on the recovery stage.** Not built. A high-gain stage reading a tiny pickup is where
an amp's hiss comes from, and modelling it is a separable claim — but a reverb that hisses at
idle is a different product decision from one that distorts, and it should be asked for
rather than assumed. The companding work in ADR-0057's commit is the evidence that a noise
floor is fiddly enough to deserve its own record.

**A `Placement` switch, as the delay has (ADR-0007).** Rejected: there is nothing to switch
between. Both stages are always in circuit, as they are in the amplifier, and the drive at
zero is the clean position.

## Consequences

The core carries the pair, `--bin tank` measures it, and every existing session and preset
is bit-identical because the drive defaults to zero — `the_tank_amplifiers_are_a_wire_until_they_are_driven`
checks exactly that, with the device changed under it.

**There is no control surface yet.** `dsp-plugins` writes `ValveKind::Tube` and a drive of
zero, so no parameter reaches the pair and no panel shows it. That was a deliberate stop:
the parameters, the Reverb panel's section and the Lab's row are written and held as a patch,
and the Lab's reverb column needs about two points it does not have before a tenth section
fits in it. Whoever lands the surface should expect to spend them in the height model
(`COLUMN_ROWS` and its neighbours) rather than on the window.
