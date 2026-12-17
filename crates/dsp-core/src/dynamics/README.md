# dynamics

Gain moved by an envelope follower: the gate, the output limiter, the compressor, and the
duck-and-swell pair in `follower`. All of them ask `primitives::envelope` the same question
and differ in what they do with the answer, which is why they sit together rather than
beside the stage each one acts on.

Two themes run through the decisions below. A time knob here is a **one-pole time
constant**, not a 10-90 % figure, so published numbers for the same control read 2.2x
smaller. And a detector reads the **dry or the input**, never the wet, because a detector
keyed on its own output follows its own decay and becomes a decay control written the hard
way.

## Decisions

### One ratio knob for gate and expander, in either of two positions

A gated-reverb sound needs a gate across the wet output. A dynamic feed — quiet playing
never reaching the effects — needs one ahead of them. Hardware splits gate and expander
with a mode switch. Here it is one block with a `ratio` parameter and a position selector:
off, into the effects, or across the wet output.

**A mode switch between gate and expander** is unnecessary, because the ratio subsumes it:
1:1 is bypass and by 8:1 the curve is already sitting on the range floor, so one knob
covers both and the switch would only name regions of it. **Hysteresis and stereo linking**
are left fixed at 3 dB and always linked, because the alternatives have no use — unlinked
detection makes the image lurch, and no hysteresis chatters. **Attenuating to silence at
the range floor** was rejected: 40 dB down already reads as a gate, and cutting to silence
reads as a fault.

It is keyed from the dry signal in both positions, so in the wet position the tail is
chopped rather than merely shortened, and the dry path the listener hears is untouched via a
separate `fed_*` copy.

Two findings a data sheet would contradict, both recorded by `--bin gate`: a time knob here
is a one-pole time constant, so the familiar 10-90 % figure is 2.2x larger (measured
2.20-2.29x across three orders of magnitude), and hold overshoots by a constant 19.5 ms,
which is the detector's own fall rather than a scaling error.

### The output limiter guarantees a ceiling rather than sounding good

Nothing bounded the output. Output Gain is a plain multiply with 12 dB of range above unity,
Character's saturator sits inside the feedback loop where it can be driven by feedback rather
than by input level, and Freeze deliberately bypasses the loop's losses. Each is a reasonable
control on its own and the combination can leave the plugin well past full scale, which is not
a setting anyone chose.

The design question is a fork this project keeps meeting: a limiter whose threshold sits
below its ceiling is a compressor doing a limiter's job and is heard on everything, while one
whose only level is the ceiling does nothing at all until the output would have clipped. The
two want different defaults, different control sets and different names. **This is the second
kind.** The limiter is insurance, so it has one control — the ceiling — no bypass, and no
threshold distinct from that ceiling.

No bypass, because a ceiling at 0 dBFS already is one: at that setting the only sample it
touches is one that would have clipped, and a switch to turn off protection against clipping
is a switch to choose clipping. `MAX_CEILING_DB` is therefore 0 and the parameter cannot be
set above it.

There is no lookahead, and gain reduction is consequently computed from the very sample it is
applied to. That makes the bound **exact rather than approximate**: the output cannot exceed
the ceiling at all, ever, which is the only property insurance is actually asked for, and
`the_output_never_exceeds_the_ceiling` tests it against input fifty times over the ceiling at
four settings.

The attack is instant, so a sustained overload is distorted rather than ducked smoothly — the
gain follows the waveform instead of its envelope. This is stated in the module header and in
the hover text rather than hidden, because it is the honest price of the guarantee and it is
only paid by settings that were already past full scale. Release is fixed at `RELEASE_MS`
rather than exposed: a control there would mostly be a way to choose between two bad outcomes,
fast enough to distort a sustained overload, or slow enough that one loud sample ducks the
next syllable. The detector is the stereo pair's peak and the gain is shared, for the reason
the gate gives — a per-channel gain moves the image every time one side is louder, and a
limiter that pans the mix on transients is worse than one that is heard.

A lookahead buffer would buy transparency at the price of reported latency on a plugin that
currently has none. That is a separate decision with a user-visible cost, recorded as the open
half rather than treated as a refinement of this one.

### Ducking keys on the input and has no attack control

The complaint was that the larger reverbs take over. The available fix was to turn the reverb
down, which buys the next phrase back by giving up the tail that was the reason for the
setting.

**The key is the input.** Keyed on the wet, a ducker follows the tail's own smooth decay and
merely shortens it, which is a decay control written the hard way; keyed on the input, it
opens when the source stops, which is the entire effect. This is not a new judgement — the
gate at `WetOutput` already keys on the dry for the same reason — so the ducker follows the
precedent rather than setting one. Reading the input rather than the dry *output* matters at a
mix of 100 %, on a send: there is no dry to be heard there, but there is still a source, and
the ducker still works.

**Three controls, and the law makes them describe each other.** Reduction is the number of
decibels the key sits above Threshold, capped at Amount. So the duck reaches its full depth
exactly when the input is Amount above Threshold — a sentence that fits in the hover text, and
one that needs no ratio control to complete it. Amount of zero is off, so there is no separate
bypass.

**There is no attack control.** The point is to clear room at the instant the source arrives,
and a slow attack leaves the wet loudest during precisely the transient that needed the room:
the setting would exist only to switch the effect off during the part that matters. The
detector's attack is instant, as the gate's detector is.

Release is therefore the only time control, and it is the musical one: short and the reverb
blooms between words, long and it stays down across a phrase. It has a floor,
`MIN_RELEASE_MS`, because the detector is a rectified peak follower and a release shorter than
a cycle of the lowest key content lets the envelope ripple at the key's own frequency — the
gain then follows the waveform rather than the level, which is distortion rather than ducking.

**"No attack control" is a claim about the code that the obvious tests do not check**, because
they all let the detector settle before reading it. Giving the detector a 5 ms attack left
every one of them passing. `the_duck_engages_on_the_very_first_sample_of_the_source` exists for
that mutation specifically, and the module header's claim is only true because of it.

The ducker runs last on the wet, after the post tone, so what steps back is the whole wet path
— delay and reverb together — rather than the reverb alone. That is deliberate: the complaint
is about what the wet does to the next phrase, and a delay repeat crowds a vocal exactly as a
tail does.

### Swell is the same detector as ducking, with a second destination

An envelope follower on the input driving "feedback or pre-delay" was asked for, to give a
swelling attack rather than an immediate one — just after a follower had been put on the input
to drive the wet level. The question was whether this is a second feature or the same one.

Same detector, second destination. This folder owns one follower, one threshold and one
release, and produces two outputs: a gain on the wet, and a scale on the decay. They are
genuinely two effects — ducking moves the level and leaves the tail alone, swell moves the tail
and leaves the level alone — but they ask the input exactly the same question, and asking it
twice would mean two thresholds and two releases for one judgement about when the source is
playing. `ducking_moves_level_without_the_decay_and_swell_the_reverse` is what keeps the two
separable; without it, folding either law into the other would still pass every other test in
the module, because each of those sets one control and leaves the other at zero.

**It drives the decay, not the pre-delay.** Both were offered. Pre-delay is a read position in
a delay line, so moving it while audio is flowing is a Doppler shift: an envelope-driven
pre-delay would retune the reverb on every transient. Driving decay has no such artefact, and
it is also the effect actually described — a tail that opens out after the note, rather than
one that arrives late. It is set per block, like matrix modulation, because `set_t60`
recomputes every line's gain and a swell is orders of magnitude slower than a block.

**The control is called Swell, not Bloom.** `regions` already has a landmark named Bloom —
"sparse early, dense late: the wash arrives after the first echoes" — and the editor shows the
region map and this panel at the same time. That landmark is a fixed shape in the density
space, reachable by moving Density and Size; this is an envelope following the input, and no
coordinate corresponds to it. One word for both would invite exactly the wrong inference.

Threshold and Release are shared, so the two effects recover together. If play-testing wants
them apart, splitting the release is the cheap half and the detector would still be shared;
nothing here is built on them being one number. The decay scale is floored at
`MIN_DECAY_SCALE`, because a decay of zero is not a reverb with a short tail, it is no reverb:
the network stops ringing and the swell has nothing to open out into. And swell's span over the
threshold is a fixed constant where ducking's is its own Amount — ducking can borrow its amount
as the span because both are levels in decibels, while swell's amount is a proportion of the
decay, which is not a distance above a threshold and so cannot also be one.

## Retracted

### A guard that measures one member of a set it assumes are equal will eventually be wrong

A panic path came out of the gate work. `send_r`, `din_l` and `din_r` were sized once at
construction and never added to the resize list, while the guard in `process` measured only
`dry_l`. A host negotiating a block over 16384 passed the guard and indexed off the end — a
panic on the audio thread, which this crate's rules forbid.

Fixed both ways: every buffer is on the list, and the guard now takes the **shortest** buffer,
so a future omission refuses the block instead of crashing. The sizing was extracted into its
own function so a test could reach it at all, since `activate` needs a host context.

The general lesson is the second fix, not the first.
