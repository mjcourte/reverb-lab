# instrument

One instrument assembled from the components, and what it can be set to. `engine` is the
chain, `settings` is what that chain is set to, `presets` are named settings, `regions`
names volumes in the space those settings span, and `tank` and `spring_tank` are
arrangements of parts around the network.

**This is the only tier allowed to name a particular instrument.** Everything below it
would serve a different one unchanged, which is the dependency order ADR-0054 states and
this folder is the exception that proves. Two of the decisions below are about exactly that
boundary: why the chain is here and not in the plugin, and why an arrangement of
amplifiers around the network is not a component.

## Decisions

### The chain lives with the components, not with the plugin

`engine` is the chain — the delay, the two pre-delay lines, the network, and the shared
output stage of micropitch, post filters, ducking and limiter, in that order, over plain
slices. It is the one module in the crate allowed to know the order of the stages, and the
crate header says so. The plugin keeps the parameters, the panel and the host contract, and
becomes the adapter it should have been.

The core held components and no assembly; the plugin crate assembled them; and `dsp-measure`
depends on the core alone. **The consequence was that nothing could measure what the
instrument does — only what its pieces do, one at a time.** Every finding about the whole was
assembled by hand from measurements of parts, two preset notes once quoted mixing times that
reproduce under no method available, and the test that guards preset notes had to *forbid*
measured figures rather than check them.

The gap has a shape worth naming: **the claims most likely to be wrong are precisely the ones
about interaction.** Series and parallel are positions on five controls rather than a routing
mode, which means the routing table in the plugin's header was a set of assertions about the
assembled chain that nothing could test.

Two details carry the design.

**Settings are made on the components, through accessors, not on a config struct.** A config
covering every parameter of every component would be a second copy of all of them, kept in
step by hand; `delay_mut` and `late_mut` hand out the pieces instead. What the engine owns is
the routing: the order, the feeds, the levels, the gate's position.

**Levels are ramps the caller renders.** A host smooths its parameters its own way, and a
block-linear approximation of that is audibly not the same thing on a moving fader, so the
caller writes one value per sample into `levels_mut` and the engine reads them. `set_levels`
fills them with a constant, which is what measurement wants.

**A config struct over everything** was how this was originally proposed, and was rejected for
then: the duplication is real and the engine does not need it to be measurable. **Leaving the
assembly in the plugin and giving `dsp-measure` a dependency on it** would make the measure
crate depend on a host framework to measure DSP — and it would still be measuring the plugin's
parameter plumbing rather than the chain. **A trait that both crates implement** would share
nothing except the name.

`--bin chain` now measures the instrument, and its first reading already said something no
component measurement could: the same network asked for a 2 s decay reads 1.72 s behind the
delay alone, 2.12 s in series and 2.52 s with the delay muted and the send up. **The routing
changes the decay of the whole**, which is exactly the class of claim the preset notes were
making blind.

Four of the engine's properties are now tests rather than prose: that the feeds place the
halves in series or parallel, that Late Level at zero is bit-comparable to a bare stereo
delay, that muting the delay does not stop it feeding the network, and that a 37-sample block
sounds like a 512-sample one. The last is what lets measurement capture at one block size and
a host run at another.

### Three feeds decide the routing, and the fourth one is refused

The instrument has two halves, a stereo delay and an FDN, and for a long time only one control
connected them: Delay → Reverb, the send. The other two connections existed but were not
controls. The delay was given the gated input at an implicit gain of 1.0, and so was the
reverb's pre-delay — the sum was written `fed + delay_out * send`.

**That implicit 1.0 on the reverb's input is the interesting one**, because it meant the network
heard the dry signal whatever the send was set to. Turning the send up added the repeats on top
rather than replacing the dry feed, so the two halves could not be put in a line at any setting.
The instrument could do parallel and it could do parallel-plus, and it was described as though
it could do series.

So the two implicit gains are parameters, Input → Delay and Input → Reverb, smoothed like the
levels and the send. Three feeds then decide the topology, and series, parallel and the blend
between them become positions on continuous controls. This is the test ADR-0029 sets for
anything that wants to be a mode: a mode needs a structural obstruction, and there was none
here — only two numbers nobody had exposed. No second signal path appears and nothing is
duplicated, because the controls sit exactly where the code already summed.

**The feeds take the gated signal, not the dry one**, so a gate set Into Effects still applies
to both halves. **They are inputs, and the levels remain outputs**: a feed decides what a half
is given, a level decides what it returns. On a tail that is already ringing these are audibly
different gestures, which is why they are not collapsed into one control per half.

**There is no Reverb → Delay feed, and that is a refusal rather than an omission.** A fourth
feed would close a loop around both machines, and nothing in this project calibrates the gain of
a loop that large. The delay's own feedback is capped by `SAFE_FEEDBACK` for exactly this
reason. The FDN's decay is calibrated from its loop length *including* its allpasses, and the
derived state is kept unreachable so it cannot fall out of step. A path from the FDN's output
back into the delay's input would sit outside both of those calibrations and inside both loops:
the stable region would depend on the delay's feedback, the FDN's decay, the send, and the new
feed, with no single place that bounds the product. **So the fourth feed is not refused because
it would sound bad. It is refused because it needs its own stability story before it needs a
knob, and nobody has written one.**

Two controls become inert in a new way: with Input → Delay at zero the whole early column does
nothing, and Delay → Reverb does nothing with it. Presets write the feeds, unlike the mutes and
solos — a preset chosen while the halves are in series would otherwise not be the preset.

The routing is pinned by extracting the two sums as free functions, `delay_input` and
`reverb_input`, and stating the positions as a table in
`the_feeds_place_the_halves_in_series_or_parallel`. Extraction is what makes the claim testable
at all; it buys nothing else, and the functions are called from one place each.

### A preset describes the instrument, not the controls

A preset is `Settings`: one resolved description of the instrument, in the units the engine
works in — milliseconds, hertz, seconds, a count of lines, the core's own enums.
`Settings::apply_to` puts it on an `Engine` and returns the routing, and the table of named
presets lives in `presets`.

A preset used to be a snapshot of the plugin's parameters: normalised times that mean nothing
without a range, tempo divisions that mean nothing without a host, link flags saying one value
is a copy of another, and eight enums that were framework derives. `dsp-measure` depends on
`dsp-core` alone, so none of that was reachable from a measurement. Moving the chain into the
core made the instrument measurable while its named starting points stayed unmeasurable.

Two things could have closed the gap. The measure crate could have grown a dependency on the
plugin — but that inverts the dependency shape the project is built on and drags a host
contract and an editor into every measurement. Or a preset could stop being a snapshot of
controls. **The second is also the truer description.** Two settings that resolve to the same
figures are the same sound however they were reached: whether a 320 ms time was typed into the
Short range or arrived as a dotted eighth at 112 BPM changes the control surface and nothing
else. What a preset is *about* is the instrument.

**The plugin resolves rather than applies.** `process` builds a `Settings` from its parameters
each block — ranges, divisions and links worked out there, where they belong — and then calls
the same `apply_to`. There is one implementation of "settings to components", and the measured
path and the played path are both that implementation. A second one is how the drift this
exists to remove gets back in.

What stays with the parameters is what only a control surface needs: which range a time was
typed into, whether a side was linked, which division a synced time came from. A resolved
preset cannot be inverted back into those — several ranges can express 320 ms, and nothing in
the figures says whether 250 ms was meant as a number or as a beat — so the plugin keeps them
alongside, as the annex that lets a preset write parameters back.

A preset is complete rather than sparse, as it always was, and for the same reason: one that
set only some settings would leave the rest wherever the last preset put them. The literals are
written as `Settings::base()` plus overrides, which keeps the source short while the result
stays whole.

`--bin presets` plays every named preset and reports its decay per band, its density and its
mixing time. The first run found the decay control to be honest in the 2 kHz band and long by a
fifth to a quarter in the bass, which is a property of the instrument that no measurement of a
component could have shown.

### A preset note may quote a figure, and only one the preset is set to

Preset notes were forbidden from carrying figures. **The ban was right when it was written:** a
preset was a pile of plugin parameters, nothing could play one, and two notes had quoted mixing
times that reproduce under no method available. A claim nobody can check is worse than no claim,
so the test banned the shape of one — a number followed by a unit.

A preset being `Settings` removed the reason. What a preset is set to is data, so a note that
quotes it can be checked against it, and what stayed in the way was the fear of parsing prose —
which turns out to be the wrong fear: **a note does not need to be understood, only scanned.**
The preset that forced it is the dual-digital one, whose identity *is* its figures: 398 ms
against 798 is the patch, and a note that says "a short side and a long one" has thrown away
what the preset is for.

So a note may quote a figure if the preset is set to it. The test scans for `<number> <unit>`
pairs and checks each against the settings in that unit: milliseconds against the delay times,
pre-delay, sweep depth and the gate's envelope; hertz against the damping and the filters and
the rates; per cent against the feedbacks, the levels and the macros; `x` against size and tap
spacing. A figure in a unit nothing is stored in passes, and a bare number passes, because in
prose it is a count rather than a claim — "three arrivals" is not a measurement. The tolerance
is half a unit, so a note may round what it quotes and may not round it into a different
figure: 797.5 ms may be written 798, and 399 fails.

**Measured figures are still not allowed**, and that rule has not moved: a decay time, a mixing
time or an echo density belongs in `dsp-measure` and `README.md`, which regenerate them. The
distinction this draws is between what a preset *is* — its settings, which are facts about the
configuration — and what it *does*, which is a measurement and changes when the engine does.

A note is now documentation that cannot rot: change a preset's delay time and the test fails
pointing at the sentence that still quotes the old one. The scan is deliberately simple and will
miss things a reader would not — a note that says "two thirds of a beat" is unchecked, and so is
one that quotes a figure in a unit the settings do not use. That is the same trade the layout
scanner makes in the editor: a cheap check that fails loudly beats an exact one nobody maintains.

### The core's preset list is the network's reverb sounds

`Circulating Delay` was a preset in this list with `delay_level: 0.0` and `late_level: 1.0` — a
delay made entirely of the feedback network, at eight lines and a ping-pong ring with one
injection point. It was there to demonstrate the continuum's claim in a single click: an FDN
wired that way *is* a multi-tap delay, so delay and reverb are one structure.

It also made the list hard to describe. Three decisions rested part of their argument on it, and
a test had to say in a comment that a preset's family is deliberately not derivable from its
levels, because this one preset was a delay with its delay silent.

So the list is what the **network** does, which is reverb sounds. A circulating delay is a delay
sound, so it left, and the figure ships as the Multitap Delay's `Circulating` preset. More
generally, where a preset wanted both halves — a delay and a tail — the tail is now the Reverb
plugin placed after the delay in the host, rather than a `late_level` inside one preset. **That
is what makes a plugin suite a suite.**

The claim it demonstrated is unaffected and is now demonstrated from the other side: it was an
FDN behaving like a multi-tap delay, and it is a multi-tap delay making the same sound. What
makes it circulate rather than repeat is that every tap feeds the loop, so the recirculated
signal is a different mixture on each pass and is re-placed in the image.

`Dual Mono Delay` came the other way for the same reason. It was held back from the Dual Delay
because it asks for a tail as well, and under this record the tail is a separate plugin, so the
delay half ships as a Dual Delay preset. Its feedback pair, 0.6 and 0.682 at 500 ms and 375 ms,
turned out to be `0.6 ^ (375 / 500)` written down — which is what Link Feedback computes, so the
preset states the rule rather than the number.

Two things got simpler. `Settings`'s levels no longer carry a delay-family preset with its delay
silent, so a reader can take the list at face value. And the Lab's `LateGroup` and `EarlyGroup`
keep their controls on their own merits rather than on one preset's needs.

### Freeze bypasses the loop's losses and rounds the read positions

Infinite hold needs the energy in the network to neither grow nor decay. So: bypass the loop's
three losses outright, and while frozen also stop the modulation and round every read position
to an integer.

**Setting the losses to unity instead of bypassing them** does not work: the decay gain is an
exponential in each line's own loop length, so no single T60 makes all of them exactly 1.0 at
once.

**Leaving the read positions fractional** is the subtle one, and the reason this is recorded. A
fractional read is an interpolation, and an interpolation is a mild low-pass — applied on every
pass. Measured over a minute, a fractional `size` lost **5.82 dB** while an integer one drifted
**+0.06 dB**, because the prime delays make every read exact at integer sizes. Rounding the
reads while frozen costs under a cent of pitch shift, once, and brings the drift to **-0.01 dB
over a minute** at any size.

Freeze is nearly free, as predicted, because the mixing matrix is orthogonal and unity gains
preserve the state's energy exactly. **The low-pass-per-interpolation fact is general and not
about freeze:** any interpolating read in a feedback path darkens what passes through it, every
pass.

### A tank is bookended by one block in two placements, not by two stages

The pair of gain stages that bookend a reverb tank in a guitar amp — one driving the input
transducer, one reading the output pickup — is **one block in two placements**: two instances of
`Valve`, the same device at the same drive, one immediately before the network and one
immediately after it. The amplifier chosen and how hard it is run are one setting each, applied
to both stages, because one gain control in an amplifier raises the whole reverb circuit's
working level.

It lives here rather than with the components. An arrangement of parts around a particular
structure is not a part, and this one names a guitar amplifier.

**The measurement that settles it.** `--bin tank` puts a 400 Hz burst into a 2 s reverb and
reads down the tail that follows, observing the third harmonic relative to the fundamental in
the same window, against the tail's own level.

*In steady state the two placements cannot be told apart.* Mid-burst, Tube at full drive:

| | H2 dBc | H3 dBc |
|---|---|---|
| bypassed | −62.0 | −67.3 |
| driver only | −15.9 | −33.6 |
| recovery only | −9.6 | −32.0 |

Within 2 dB of each other on the third, 45 dB above the bypassed floor. A nonlinearity in front
of a nearly linear network and the same one behind it make the same amount of distortion. **Had
the question been asked this way, the answer would have been that the two placements are the
same effect, and that is the trap.**

*In the decay they are opposite.* The slope is dB of harmonic ratio per dB the tail falls, by
least squares over sixty readings a column:

| drive | driver | recovery | gap |
|---|---|---|---|
| 0.25 | −0.39 | +1.14 | 1.53 |
| 0.40 | −0.39 | +1.17 | 1.56 |
| 0.55 | −0.38 | +1.19 | 1.57 |
| 0.70 | −0.38 | +1.14 | 1.52 |
| 0.85 | −0.38 | +0.95 | 1.33 |
| 1.00 | −0.38 | +0.70 | 1.07 |

The driver's figure is **the network's own and not the stage's**. A harmonic made at the input
reaches a probe through the network's response at 1200 Hz while its fundamental arrives through
the response at 400 Hz, and those decay at slightly different rates; −0.38 is what that costs.
The driver sits on that baseline at every drive and for either device, which is what "its
distortion is just more signal" means. The recovery stage departs from the baseline by about
1.5 dB/dB, because a compressive stage makes distortion in proportion to level and the tail is
what it is given.

So the pair is two effects: one puts distortion *into* the reverb, where it is reverberated and
decays with everything else, and one makes distortion *out of* the reverb, where it fades as the
tail fades. Neither placement can imitate the other.

**Why no gain stage in front of either.** A recovery stage amplifies a very small signal by a
lot, which was the reason to expect one would be needed to reach its own knee. Measured, the
network's peak output *exceeds* its peak input by between 1.4 and 10.3 dB depending on the mode
layout, because modes sum. Both stages see at least as much as drove the tank, so lowering the
valve's threshold reaches the signal without any input gain, and the ceiling stays at full scale
rather than at `1/gain`. Worth stating plainly, because it would otherwise look like a missing
feature: a gain in front with makeup behind would have been *safe* here in a way it is not in the
delay, since neither stage is inside the network's recirculation, so a ceiling here cannot
shorten the decay. The reason there is no gain is that the measurement said none was needed.

**What the control's travel is worth.** The gap narrows above about drive 0.7, and the cause is
in the device rather than in the arrangement. A valve's drive is a threshold coming down; at
full drive the threshold reaches zero, so the conduction term that moves the operating point is
driven by the whole rectified signal rather than by what exceeds a knee. A shift proportional to
level is scale-invariant — the same *relative* distortion at every level — so the stage stops
linearising as the tail decays. This is a property of `Valve`, and it was harmless on the
character axis, where nothing was ever asked to linearise as a signal faded. It is not harmless
here, and it is recorded rather than fixed, because a conduction floor would change all five
character devices and their measured table. **The useful travel of this control is the lower two
thirds**, which is where the default sits.

Three alternatives were rejected. **Two independent drives** — the driver's "reverberated fuzz"
and the recovery stage's "tail breaking up" are genuinely different sounds and a balance between
them is defensible, but one control is the minimum that delivers the pair, and the measurement
deliberately drives each alone to keep the claim clean; the ratio between the two is one constant
if a second control is ever wanted. **Noise on the recovery stage** — a high-gain stage reading a
tiny pickup is where an amp's hiss comes from, and modelling it is a separable claim, but a reverb
that hisses at idle is a different product decision from one that distorts, and it should be asked
for rather than assumed. **A `Placement` switch, as the delay has** — there is nothing to switch
between: both stages are always in circuit, as they are in the amplifier, and the drive at zero is
the clean position.

Every existing session and preset is bit-identical because the drive defaults to zero, which
`the_tank_amplifiers_are_a_wire_until_they_are_driven` checks with the device changed under it.

## Retracted

### Five measurements that lied first, all from one bench

Each is a trap the next person would fall into.

1. **The driver was never in the chain.** The edit that was meant to place it matched nothing, so
   for an hour every reading of it was exactly a bypassed pair — the sound was plausible, the code
   read correctly, and the numbers were a lie.
   `each_tank_stage_is_wired_to_its_own_end_of_the_network` exists for this: it asserts that
   driver-only differs from bypassed, that recovery-only does, and that the two differ from each
   other, which also catches one stage being called in both places.
2. **One capture is not a measurement.** The per-probe ratio scatters by tens of dB between mode
   layouts, because the harmonic and its fundamental travel through independent responses. The
   first table read −30, −27, −48, −38, −36 dBc down a column that should have been flat. Six
   layouts, two tones and a regression over all sixty readings is what made the trend visible.
3. **The limiter was in the measurement.** `MAX_CEILING_DB` is 0 dBFS and cannot be lifted out of
   the way, so a bench with the wet path at unity measures the limiter too: the peak read exactly
   1.000 at five of six sizes. Both stages sit ahead of Late Level, so trimming there is the way
   out.
4. **A hard-gated burst sets a floor.** Its edges are broadband, the network reverberates them,
   and that lands in the harmonic's bin: every column bottomed out near −55 dBc at once.
   Raised-cosine ends let the ratio keep falling.
5. **A single probe frequency cannot see rate-dependence**, which is the same mistake the tape
   hysteresis work records for loop area, reached from a different direction.

### Which side of a tremolo pulses deeper is a fact about the delay time

The tremolo has two positions, mirroring the gate's: `Input`, ahead of the dry split, so the dry
heard under the effects pulses with them; and `IntoEffects`, on the effect feed alone, leaving the
dry steady underneath. The structural difference is small and exact — `fed` is copied from `dry`,
so `Input` reaches the effects as well, and the *only* thing that changes is whether the dry term
in the output mix has been through the tremolo.

The first test written for it asserted the obvious consequence: with half the dry in the mix, the
position that also pulses the dry should pulse deeper. **It failed.** `Input` measured 0.235 and
`IntoEffects` 0.365, the wrong way round by half as much again.

The explanation is not about the positions at all. A tremolo in front of a delay sends a pulsing
signal into it, and the repeat comes back a delay time later still pulsing. Where that lands
against the tremolo's own cycle decides whether it reinforces the dry's pulse or fills its
troughs, and at the engine's default 50 ms against an 8 Hz tremolo it is 0.4 of a period — next to
the null. `--bin trem` sweeps it:

```text
  delay only          periods    Input   Send
    31.25 ms            0.25      0.967   0.802
    62.50 ms            0.50      0.200   0.286
   125.00 ms            1.00      0.999   0.664
   187.50 ms            1.50      0.231   0.351
   250.00 ms            2.00      0.999   0.636
```

At a whole period the two pulse together and the dry's survives nearly intact; at half a period
they oppose and most of it cancels, and the position with the *steady* dry is the livelier of the
two. **The ordering reverses twice inside one sweep.** Opening the network moves the figures
again, because a tail is a low-pass on the envelope, and it reverses most of them.

So the test was rewritten to measure the structural claim with the wet path silenced, where the
only difference left is the one being asserted, and a second test pins the reversal itself at one
period and at half of one. Both catch a swap of the two positions; neither would have caught it at
50 ms, where the two happen to sit close together.

The general shape of this is familiar: a measurement taken at one operating point, confidently
read as a property of the thing rather than of the point. The difference is that here **the
default operating point was the worst one available**, and the first number looked plausible
enough to write a test around.

### The distinctness line was three different answers depending on the draw

`--regions` reported distinctness from a single capture. Run against single layouts, the same
shipped settings gave:

```text
 layout -0.06   Chamber and Plate too close
 layout  0.00   Room and Hall too close
 layout  0.03   Room and Hall too close
 layout  0.06   Room and Chamber, Room and Hall, Chamber and Plate
```

One capture, one verdict, and the verdict ranges from one pair to three, and not the same pair.
**A tool that answers a yes-or-no question differently depending on an unobservable is not
reporting a weak result, it is reporting a different thing each time.** Averaged over five mode
layouts, one collision survives in four of five, and sub-majority near misses are printed rather
than dropped, because "collides in two of five" is information.

The surviving collision points at the metric rather than at the regions. Room and Hall are an
octave apart in size and 0.17 apart in density and still measure the same: echo density has no
resolution left up there, mid 0.973 against 0.990 and late 1.004 against 1.002, so only the early
window discriminates. Size and density also push mixing time in opposite directions, so 182 ms
against 140 ms is two large effects nearly cancelling. Fix the measure before moving any landmark.

Averaging did not merely tighten the error bars here, it changed which question got answered. The
pair it names is one a single capture at the default layout also named, which is luck: the layout
one nudge away names a different pair, and no amount of care in that capture would have revealed
it. A later diffuser fix renamed the pair again, from Room and Hall to Ambience and Hall, which is
a stronger argument for the measure being blind than either reading alone. A verdict a bug fix
elsewhere can rename was never a verdict about the landmarks.
