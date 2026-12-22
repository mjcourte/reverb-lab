# effects

Components assembled from the primitives: a micropitch pair, a tremolo, a ring modulator, a phaser cascade, a dispersive delay line and a bank of sines voiced from partials. The stereo delay is large enough to own a folder, `stereo_delay/README.md`.

**What puts a thing here rather than in `instrument/` is that it would serve a different instrument unchanged, and knows nothing about the order of the stages.** Not how complete it is: `instrument/`'s two tanks are as self-contained as anything here, and they are up there because each is an arrangement that names a particular amplifier. `spring.rs` is the case to watch, because `Spring` is one operator and `instrument::spring_tank::SpringTank` is three of them inside a pair of amplifier stages, and both get called a spring tank.

Several of these exist because something in the network could not reach them, and each of those is the structural obstruction ADR-0029 demands before a second signal path is allowed. "The network cannot do it" is exactly the claim that gets asserted rather than shown, so each obstruction is stated below as arithmetic and measured in a bin.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### Detune

Both read a delay line at a rate different from the write. A real shifter's read pointer drifts and must be spliced back, at

```text
    interval = window / |1 - ratio|
```

At nine cents the ratio is 1.0052, so the splice is about 190 times rarer than at an octave, a figure depending only on the detune and not on the window. Micropitch is tractable for exactly that reason, and a shimmer is not a bigger number on the same control: it is where the artefact this design hides becomes the whole problem.

The downward side is the *reciprocal* `1/r`, not the mirror `2-r`. The two agree to first order and then diverge: at 40 cents a shared inverted phase measured -40.90 against -40.00 asked, so the sides run independent phases.

### A comb and an allpass cascade cannot reach each other

A comb nulls at `(2k+1)/2tau`, evenly spaced, every null a fixed multiple of the first. An allpass cascade nulls where its accumulated phase passes an odd half turn, which is `arctan` in frequency and so at ratios no delay produces. Two first-order sections make half a turn at the break frequency, and half a turn against the dry cancels, so `2n` sections summed with their own input give `n` notches and sweeping the break walks them. Each stage is a quarter turn at the break, so `n` stages are `n/4` whole turns there: the break is a notch only where `n` leaves two, and at four or twelve it is a *peak* with the notches either side. A statement generalised to any even count measures the opposite of what it says at half of them.

Feedback round the cascade is bounded by the cascade being allpass: `W = X / (1 - g H)` with `|1 - g H| >= 1 - g`, so any `g` below unity is stable whatever the stage count or sweep position, at a resonant peak of `1 / (1 - g)`.

Measured from both sides as well as argued: `--bin phaser` reads the cascade at 0.35 to 0.42 comb coherence across every stage count, against the Flange preset's 0.983 on the same figure at the same window.

### The harmonic tremolo's split reconstructs exactly

```text
    out = lp(x) * g(t) + hp(x) * g(t + band)
```

The split is complementary: `hp(x) = x - lp(x)` is a first-order highpass at the same corner, so the two halves sum back to the input. At a band offset of zero both take the same gain and the output is the plain tremolo bit for bit, at any crossover, which is what makes the zero end provable rather than merely quiet. `band = 180°` is the harmonic tremolo and everything between is on the axis.

### Ring modulation is one gain law with two boundaries

```text
    y = x * g,        g = (1 - depth) + depth * c,        c in -1 ..= 1
```

The mean over a cycle is `1 - depth`, which is the share of the input tone that survives, so at `depth = 1` the tone is gone and only the sidebands are left: ring modulation. The minimum is `1 - 2 depth`, which changes sign at `depth = 1/2`, so below a half the gain is an envelope and above it the signal inverts for part of every cycle. Both boundaries fall out of the expression rather than being chosen.

The first of the three boundaries is a *rate* and not a depth: an envelope below the bottom of hearing is heard as the level moving, and the same envelope above it as partials. So the three names are volumes in the `(rate, depth)` plane, the way the network's rooms are volumes in its own space, and `ringmod::region` is where a setting is asked which one it stands in.

A Mix control is Depth again. Blending dry against wet at `m` gives `(1 - m depth) + m depth * c`, the same law at depth `m * depth`, so a Mix knob would be a second name for one control and a patch reachable two ways.

### Dispersion needs a group-delay maximum at an interior frequency

A helical spring carries dispersive waves: group velocity depends on frequency, so an impulse arrives as a chirp. A spring has two chirp series. The main one exists only below a transition frequency `fC` and has its maximum group delay **at** `fC`, so lows arrive first and it ascends; the second is wideband with maximum group delay at DC, so it descends, and sits at least 30 dB down.

Every delay line in this design has constant group delay, and a plain first-order allpass is monotonic across the band, so neither can produce an interior maximum at any length or coefficient. The stretched section can:

```text
    H(z) = (a + z^-k) / (1 + a z^-k)
```

The `k`-sample delay folds the first-order curve into `k` lobes, placing a group-delay maximum at an interior frequency, and `k = fs / 2fC` puts it at the transition. Every section shares one stretch and one coefficient; the shape comes from the stretch.

One pass through the cascade, arrival of each band's energy in ms (`--bin spring`):

| sections | coeff | 300 Hz | 1 kHz | 2 kHz | 3 kHz | 4.2 kHz | 8 kHz |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 25 | 0.72 | 1.8 | 1.8 | 2.1 | 2.7 | 8.1 | 1.9 |
| 100 | 0.40 | 6.0 | 6.4 | 7.9 | 11.7 | 21.6 | 7.1 |
| 100 | 0.72 | 3.2 | 3.4 | 4.3 | 7.0 | 28.4 | 3.8 |
| 100 | 0.85 | 2.4 | 2.5 | 3.0 | 4.6 | 23.2 | 2.7 |

Every row climbs to the transition and drops past it, and chirp length, the latest band minus the earliest, grows 4.9 ms at 25 sections to 25.2 ms at 100 at the tuned coefficient.

### A new pitch is what no linear network can make, and a rotation makes it for four multiplies

Every stage of the network is linear and time-invariant but for its modulation, so what comes out holds the frequencies that went in, moved by at most the modulation's few cents. An octave above a partial is energy at a frequency the input never had, which is the obstruction ADR-0029 asks for, and no setting reaches it.

Each oscillator is a rotation read as its imaginary part:

```text
    z[n+1] = z[n] w,      w = exp(i 2 pi f / fs),      y = A Im z
```

Four multiplies and two adds a sample. A new frequency is a new `w` at the block edge with `z` carried through, so a glide keeps its phase and has no seam. Rounding walks `|z|` off one a little every sample, which over a held minute is an audible drift, so `|z|` is put back to one once a block. An interval that would sound past 0.45 of the rate fades out at the last step it could sound, so it neither folds back to a wrong pitch nor freezes into a constant.

## References

- Dattorro, "Effect Design Part 2: Delay-Line Modulation and Chorus", JAES, 1997. Interpolated delay reads, and the crossfade a two-tap detune needs.
- Smith, *Physical Audio Signal Processing*. Allpass phasers, and dispersion as an allpass chain.
- Välimäki, Parker and Abel, "Parametric Spring Reverberation Effect", JAES, 2010. The two chirp series and the transition frequency.
- Parker, "Efficient Dispersion Generation Structures for Spring Reverb Emulation", EURASIP Journal on Advances in Signal Processing, 2011. The stretched allpass cascade.

The harmonic tremolo is the Fender Brownface circuit, which has no paper; what it does and does not sound like is in its decision below.

## Decisions

### Offer a few cents of detune instead of a pitch shifter

A few cents, opposite on each side, with a 50 ms window and a 50 cent ceiling, which are what keep the splice rare; raising either forfeits the argument in the mathematics above. **An equal-power crossfade is wrong here**: the two taps carry the same signal half a window apart, so they are strongly correlated and their amplitudes add rather than their powers. `sin² + cos² = 1` is flat where `sin`/`cos` bulges 3 dB mid-crossfade, and at multi-second intervals that is a slow swell, which is more obvious than a wobble rather than less.

`--bin cents` measures detune to within 0.053 cents from 1 to 50 cents. `--bin ridge` exists because zero crossings are the wrong instrument for a two-tap shifter: the tap-phase gap moves where the summed waveform crosses zero without moving where its energy sits.

### A detune that sits still is a comb, so it drifts, and the pair drifts in opposition

A micropitch voice against a dry signal is two copies a fixed interval apart, and the interval is small by design, so over any short window the two are nearly in tune and what the ear gets is a comb whose notches crawl. Fixed, that comb is a timbre: the ear finds it and holds on, and the effect stops reading as a second player and starts reading as a filter. Real doubling does not sit still, two takes wandering against each other by a cent or two over seconds, and that wander is most of why two takes sound like two players.

`set_detune_mod` gives the pair a depth in cents and a rate in hertz, folded into `step`, the amount the read pointer walks by, which *is* the pitch. Folded rather than applied beside it, so turning the depth off puts the component back exactly where `set_side_cents` left it.

**Each side drifts in its own direction**, signed by the sign of that side's own cents, so a pair at +8 and -8 with a depth of 1 travels +7..+9 and -7..-9: the pair widens and narrows rather than sliding. A side set to no detune has no direction to lean and is left alone, since a side whose whole setting is "not detuned" must not acquire one from a depth knob. **The two sides drift in opposition**, half a cycle apart, because two voices at the same point of the same wobble are one voice twice as loud, which is the thing a doubler exists not to be.

The drift is bounded at half the detune range so a wobble cannot swing a side through zero: a side that crossed over would change which way it leans mid-cycle, and the crossfade would hear that as a jump rather than a bend.

It runs at control rate, one update per `MOD_STRIDE` samples. The detune is two `powf` to recompute and the drift is a fraction of a hertz, so per sample would be paying audio rate for a control-rate quantity. The panel draws it from `Lfo` and the same sign handling the audio uses: a picture drawn from its own idea of the waveform is a second implementation, and the first time the two disagree the picture is the one that convinces.

### A phaser needs a second kind of allpass

`LatticeAllpass` sits beside the Schroeder one and `phaser` is the cascade. The obstruction is in the mathematics above: a comb and an allpass cascade do not reach each other, which is what ADR-0029 requires. **Putting the first-order allpass in `primitives::magnitude`** was rejected because the property it shares with the Schroeder section, unity magnitude at every frequency, is the one that classifies it, and nothing in `magnitude` has it. That module is named for the property it does not share.

**The sweep's mix is a crossfade and the cascade's depth is not.** Vibrato is the sweep at full wet, so that control has to reach a place with no dry in it; a cascade at full wet has no notches at all, the notches being the interference. Two controls that look alike and are not.

**The coefficient is interpolated, not held.** Reading the sweep once per segment and interpolating cuts the error against a per-sample reference by fifteen to thirty times at every rate tried. Segmenting at a fixed length rather than at the host's block boundary is what makes the output independent of block size, which `the_block_size_the_host_chooses_cannot_be_heard` holds bit-exactly.

### A harmonic tremolo is a second phase offset, not a second effect

One more control on the existing oscillator, a phase offset between the two bands, in the same units and of the same kind as the offset between the two channels that was already there. The crossover is a second knob and is inert while the offset is zero. The exact reconstruction is in the mathematics above, and is what makes `a_band_offset_of_zero_is_exactly_the_tremolo_it_was` exact rather than a tolerance. It also lands the Tremolo panel on a shape it already had: **Stereo** is the offset between the two sides, **Bands** the offset between the two halves of the spectrum, each with a plain tremolo at zero and a different named effect at half a turn.

**What this gives up.** The real circuit's two filters are not exactly complementary. They are an RC lowpass and an RC highpass whose phase responses differ, and the error between them contributes to the swooshiness the circuit is liked for: the bands do not merely trade energy, they also partly cancel near the crossover. Exact reconstruction is chosen over that deliberately, because it is what makes the zero end provable. A pair that nearly reconstructed would make the plain tremolo a signal that had been through a filter pair and come back almost unchanged, and "almost" is the thing a mode switch exists to avoid. The phase error is a candidate for a later control on the split itself.

The cost is one one-pole filter per channel, run only when the offset is non-zero, so `Tremolo` is no longer only a gain: it owns a filter pair, and `prepare` and `reset` have work to do.

### Ring modulation is one control with tremolo, and a second block all the same

The axis is continuous and the panel is one knob, with both boundaries falling out of the gain law above. Three things stop it being a wider range on `Tremolo`, in increasing order of how hard they are to work around.

1. `Tremolo` reads its oscillator four times a block and interpolates. That is right for a cycle hundreds of blocks long, a gain stepping at the block edge being a click that cost three commits, and nonsense for a cycle shorter than one block. A carrier read per block is not a slower carrier; it is the block length aliasing the carrier down to something nobody set.
2. A rate threshold choosing between the two paths inside one block would be a mode with no switch on the panel, and the gain law would step where the paths met.
3. **`Tremolo::set_depth` is a shipped parameter with a promise attached**: the gain lies inside `1 - depth ..= 1` and never exceeds unity, which the Tremolo's panel, presets and tests all rest on. A carrier through zero exists to break that promise, and the depth that first reaches silence there is half of this one's. Widening it would re-map a control that saved projects already hold.

So there are two blocks over one `Lfo`, and the duplication is the carrier's offset arithmetic, which is one line. `a_blend_against_the_dry_is_this_control_again` makes the Mix arithmetic checkable and `the_panel_offers_no_blend_because_depth_is_the_blend` is what stops the knob reappearing.

**Nothing band-limits the product, and that is measured rather than assumed.** A sine carrier cannot fold at any setting offered: the highest partial it can make is the carrier's ceiling above the input, which does not reach Nyquist at 48 kHz. Every other point on the shape axis gives the carrier harmonics of its own, and those do fold. At the square end with a carrier near its ceiling the folded energy reaches about 22 dB below the input tone, which is plainly audible. It is left in rather than oversampled away on three grounds: the sine end is provably clean, the folding is the carrier's harmonics and not the product, and the player hears the result of a knob they are holding. **This is the part of the record most likely to be superseded**; if oversampling is added it should be only for the shape axis at a high carrier, and the figures to beat are in `--bin sidebands`.

Three consequences are worth knowing. Tempo sync reaches one of the three regions, the fastest division a host offers being near the bottom of hearing, which `a_synced_carrier_cannot_reach_the_clangorous_end` holds. The shape axis is a timbre control at audio rate and an aliasing control at the same time, and nothing on the panel separates them. And half a turn of carrier phase cancels on a mono sum exactly, the two sides' gains being reflections of each other about the dry; the range reaches it deliberately, and `half_a_turn_of_carrier_phase_cancels_in_mono` is where the cost is written down.

### Dispersion is its own structure, built from the stretched allpass

`spring.rs` is its own structure, touching nothing in the FDN, because no coefficient of the network reaches dispersion: it is a different operator, and `--bin groupdelay` has long recorded the network as a flat mean with a large spread, which is a diffuse field rather than a dispersive one. Which section produces the chirp, and why two others cannot, is in the mathematics above and in `DEAD-ENDS.md`.

This is the first time the one-structure stance was answered with "no" on a measured obstruction rather than a suspected one, and the stance held: the obstruction was demonstrated before the second path was built, and the second path shares the primitive rather than forking the engine. A hundred sections per line stay out of Lab, Delay and Reverb.

**Section count is the length, and a hundred is where it stops paying.** Measured at a 37 ms spring, so the gap between echoes is 37 ms:

| sections | chirp length | drips | chirp ÷ gap |
| --- | --- | --- | --- |
| 25 | 6.3 ms | 8 | 0.17 |
| 50 | 12.6 ms | 10 | 0.34 |
| 100 | 25.2 ms | 21 | 0.68 |
| 128 | 32.3 ms | 22 | 0.87 |

Chirp length grows straight with sections and the drip count does not: 50 to 100 buys eleven drips, and twenty-eight more on top buys one. Past about two thirds of the gap each chirp is still sounding when the next arrives, so what is bought after that is overlap rather than drip, and a hundred is where it turns, which is also the figure the literature uses.

**The loop filter sits above the transition, not on it.** The drip lives at `fC`, because that is where the group delay peaks, so a one-pole lowpass at exactly `fC` inside the feedback loop took 2.4 dB out of the chirp band on every traversal against the 1.9 dB the feedback itself costs: the drip was gone by the eighth pass while the low end rang past the twenty-fourth, and play-testing described it as only being right with everything maxed, which is what running out of drip sounds like. A second-order section above `fC` instead, because the two jobs want opposite slopes, the repeated lobes above `fC` wanting suppressing hard and the band below wanting leaving alone. 12 dB an octave starting above does both where 6 dB an octave starting at it did neither, and the bar is a tenth of a decibel a pass, under a twentieth of what the loop already costs at feedback 0.8. The filter is placed on the *achieved* transition and not the one asked for: the stretch is whole samples, so a profile asking for 4.4 kHz lands at 4.8, and placing the filter off the request put it 540 Hz low and cost four drips for nothing.

**The coefficient trades the skirt against the peak.** A first-order allpass has group delay `(1-a^2)/(1+2a cos(w)+a^2)`, which tends to `(1-a)/(1+a)` at low `w` and to `(1+a)/(1-a)` at the lobe edge, so raising it *shortens* the delay away from the transition: 11.7 ms to 4.6 ms at 3 kHz under a 4.8 kHz transition, going from 0.4 to 0.85. It is how sharp the drip is, not how long.

That also bounds it from above. A loop decays per **traversal**, and dispersion makes the traversal time depend on frequency, so decay per second is decay per trip times trips per second and the loop filter reaches only the first of those:

| band | loop time | trips/s | decay | per trip |
| --- | --- | --- | --- | --- |
| 2 kHz | 41.3 ms | 24.2 | 61.7 dB/s | 2.55 dB |
| 4 kHz | 57.7 ms | 17.3 | 49.2 dB/s | 2.84 dB |
| 4.8 kHz | 95.6 ms | 10.5 | 26.0 dB/s | 2.49 dB |

Decay per trip is near-constant, which is the loop gain and the filter behaving; decay per second is not. At a coefficient of 0.72 the transition goes round less than half as often as 2 kHz and rings about 2.3 times as long, left exposed after its neighbours have gone, which play-testing heard as an accumulating harshness rather than as reverb. A lowpass cannot reach it, because it changes how much is lost per trip and not how many trips happen; `DEAD-ENDS.md` has that null result. The coefficient can, because it is what concentrates the group delay:

| coeff | 2 kHz | 4 kHz | 4.8 kHz | spread | chirp |
| --- | --- | --- | --- | --- | --- |
| 0.40 | 36 | 44 | 39 | 8 | 15.6 ms |
| **0.55** | 40 | 45 | 34 | **11** | 21.6 ms |
| 0.72 | 62 | 49 | 26 | 36 | 25.2 ms |

The shipped 0.55 cuts the imbalance from 36 to 11 dB/s for 14 % of the chirp length, and the bump goes with it: 4.8 kHz measured +1.9 dB above the band average and a local peak, and measures −9.4 dB on a curve that falls monotonically. Flattening the cascade costs drips and feedback buys them back, 0.78 to 0.86 taking 15 back to 20, a spend that was not available before: feedback multiplies whatever per-trip difference is left, so under a sharp cascade it bought a louder ring rather than a longer drip.

Section count is the length and the cost; the coefficient is the shape.

### Sines voiced from partials are in tune, and a tenth of a second late

`Resynth` sounds each partial a caller hands it at a few intervals, one voice a partial, keyed by the identity the caller follows it by. It takes plain figures and not a `Partial`, because the follower is in `dynamics/` and this tier knows only the primitives; whatever owns both does the handing over.

From `--bin resynth`, a source through the resonance detector at its defaults, the follower and the voices:

| | |
| --- | --- |
| a sine's voice against the sine, 125 Hz to 4 kHz | within 0.04 cents |
| the same at 63 Hz | 1.6 cents |
| a harmonic tone's voices, the resolved harmonics of 110 to 440 Hz | within 4 cents, most under 1 |
| voices near no harmonic, the wrong notes | 47 to 54 dB under the rest |
| a voice's level against its source | within 0.01 dB |
| onset to half level | 59 ms at 8 kHz to 101 ms at 125 Hz |
| release to 40 dB down | 229 ms at 2 kHz and up, 512 ms at 125 Hz |

A voice is in tune past what any single block's reading is, because the reading's scatter is around the true frequency and the voice's glide averages it. A unison voice a hundredth of a cent off beats once in minutes, so it is a second voice on the note rather than a beating one.

**The timing is the detector's**, and a voice can be no quicker than the decision that names its partial. Onset is the persistence that keeps a drum hit from arming a partial, plus the 30 ms glide; release is the detector's hold, which is slow to let go for the reasons in `../dynamics/resonance/README.md`. Upper harmonics the bank cannot resolve get no voice rather than a wrong one, which the stray row is the measure of.

Cost, from `cargo bench -p dsp-bench --no-default-features --bench core -- resynth`, one run on an x86-64 host: 29 ns a sample for eight voices at unison, 116 for thirty-two, 172 for thirty-two at four intervals. A voice is about 3.6 ns and each further interval about 1.3 ns a voice.

### A voice's shape is its odd harmonics, and the loop's voices stay sines

A voice can be a triangle, a sine or a square, on the LFOs' axis, so the Voicing and the Lab's late voices offer the shapes the suite already names. The LFO's own waveforms are not used: a voice sits up to 0.45 of the sample rate, where a corner folds back as an inharmonic tone. So a shape is its odd-harmonic series up to the fifteenth, each harmonic left out once it reaches the ceiling, and the square's series is Lanczos-weighted so its edges ring by about a percent rather than the nine of a cut-off series. How the series is built is in `resynth.rs`.

The Cascade's fed-back voices, `TailLoop`'s, stay sines. A shaped voice's harmonics would come back from the network as partials of their own and be voiced in turn, a second chain that `Lineage` does not know is related to the first and so cannot bound against it.

Cost, from `cargo xtask bench core -- resynth/` on an i7-11700: thirty-two voices at four intervals take 594 ns a sample as squares against 174 as sines, about three and a half times, since each oscillator runs up to eight harmonics through the recurrence. At the sine the series is not run, and the sine row is what it was before Shape.

### A voice starts from where its partial sits, read against its own oscillator

Each interval has a pan. Played to one output, `Resynth::process`, a pan has nowhere to go and is ignored. Played to two, `Resynth::process_stereo`, each interval is placed at constant power from an angle, and the pan moves it a quarter turn either way from there: from the centre, -1 and 1 are hard left and hard right.

The angle is the centre unless the caller passes the two sides the partials were read from. Then **each voice reads where its own partial sits**, with one more rotation at the partial's frequency multiplied into each side and smoothed over 50 ms. That is a lock-in amplifier: it reports the partial's level on the left and on the right, and the angle between them is where the voice starts. The gains are scaled so each side matches what the partial carries there, because the partial's level was read off the mean of the two sides. A partial hard left comes back hard left at its own level, and a centred one at one on each side, which is the mono path.

**The alternative was a second detector**, one a side, so that each side had partials of its own. That is twice the analysis, and the detector is the costliest stage in the chain: its bank is about 450 ns a sample. It would also answer a different question. Two detectors find two sets of partials that then have to be paired up, and a partial on both sides is one note and not two. The lock-in asks one question per voice, how much of this voice's partial is on each side, and it can only be asked because the voice already knows the frequency to the cent.

What the reading hears besides its partial is its neighbours. A one-pole over 50 ms lets a partial 100 Hz away through at about 3 % of its level and one 20 Hz away at about a sixth. Two partials 100 Hz apart, one hard left and one two thirds right, are each placed within 0.02 of their own level on each side (`a_voice_sits_where_its_partial_does_in_the_image`). Shorter would follow a partial crossing the image sooner and hear its neighbours more.

Cost, from the same bench at thirty-two voices and four intervals: 167 ns a sample to one output, 259 to two from the centre, and 359 to two from the image. Reading the image is about 3 ns a voice, where a second detector would be about 450 ns whatever the voices.

### Voices fed back are bounded by their lineage, not by their gain

Sines at an interval of a tail's partials, fed back into the network that makes the tail, come back as partials and are voiced again. Each return is the voice's level times what the network does to a held sine at that frequency, and `--bin feedback` reads that off the Cascade's network: its mid against the sine, 200 Hz to 8 kHz.

| decay | median | 99th percentile | peak |
| --- | --- | --- | --- |
| 0.3 s | -6.0 dB | +2.0 dB | +5.0 dB |
| 3 s | -2.4 dB | +6.4 dB | +11.7 dB |
| 20 s | +2.1 dB | +12.9 dB | +20.6 dB |

That is before a band is lengthened, which adds to it. A ceiling on the voices' gain that held the loop under one at 20 s would be 20 dB down, and inaudible at 0.3 s. That ceiling is in `DEAD-ENDS.md`.

**`Lineage` bounds each generation against the one before it instead.** A partial within 30 cents of where a voice was sent is that voice's child, and it is voiced no louder than its parent sent. With the voice gain `g` under one, each generation is at most `g` times the last, whatever the network does in between, and a chain of them dies away. A child keeps its bound for as long as it is followed by the same id, so a parent that stops does not promote its children to originals. Unison has no place here: a voice at its own partial's pitch is its own child, which the bound can hold but not bring down, so it would freeze the note. The Cascade's interval menu leaves it out.

From `--bin feedback`, the Cascade's chain with a 220 Hz note of four harmonics, an octave up, in dB RMS of the mid:

| setting | arm | loudest second | 8 s after | 29 s after |
| --- | --- | --- | --- | --- |
| Decay 3 s, Length 3x, 50 % | off | -11.1 | -72.0 | -230.3 |
| | lineage | -9.2 | -62.6 | -220.2 |
| | unbounded | -8.4 | -49.6 | -200.2 |
| Decay 20 s, Length 8x, 90 % | off | -5.7 | -11.4 | -26.7 |
| | lineage | +6.3 | +5.1 | -9.6 |
| | unbounded | +32.5 | +29.9 | +18.2 |

At the far corner the bounded tail is 12 dB over the plain one at its loudest and then falls at the plain tail's own lengthened rate; unbounded it climbs nearly 40 dB and is still 18 dB up at half a minute. At the middle setting the generations are plainly there, from -54 dB at 1760 Hz against -106 dB plain, and the whole tail is 2 dB louder.

The bound has one gap it does not close. A child the tracker loses and finds again under a new id is an original for a block, and its voice is sent at its full level times `g` once before its own children are bound again. The tests and the far corner above include whatever that costs.
