# effects

Complete effects assembled from the primitives, each one independent and each one a block a
front end can stand on: a stereo delay, a tremolo, a ring modulator, a micropitch pair, a
phaser cascade and a spring tank.

Three of these exist because something in the network could not reach them, and each of
those is the structural obstruction ADR-0029 demands before a second signal path is allowed.
The records below say what the obstruction was and how it was measured, because "the network
cannot do it" is exactly the claim that gets asserted rather than shown.

## Decisions

### A ping-pong needs three things at once

The stereo delay had cross-feed and could be fed a mono source, and still would not
ping-pong. Alternation requires all three of: a mono source, feedback that goes **across**
rather than to itself, and the signal entering **one side** to begin with. The third was
missing, so symmetric input made the two lines identical and the result was mono. `Delay
Input` supplies it, and a test asserts repeats alternate sides one delay apart.

Drop any one of the three and it stops alternating, so each is checked separately. That is
also why the explanation is worth stating once: it looks like a bug in cross-feed when it is
a bug in routing.

**Two bugs in ring separation had the same shape**, both found by the isolation test and both
invisible to a level or decay measurement. The **side** component was injected undiffused, on
the reasoning that the side path only needs to carry difference information; it cannot cancel
against a time-smeared mid, so it bled at -4.4 dB, and an identical second diffuser chain —
identical coefficients, which the cancellation depends on — puts it below -120 dB. And
**contiguous** rings gave one side all the short delays and the other all the long ones, a
1.69x level difference, where strided rings bring it to 5 %.

The cross-feed eigenvalue tests carry the mid/side argument: mid is untouched by cross-feed
at any amount, side is destroyed at exactly 0.5, and at 1.0 the matrix is a permutation and so
orthogonal again. `--bin ringpan` is the measurement.

### Cross-feed is a pair, because the sides need not agree

The two lines were fed from each other through one number, the matrix `[[1-c, c], [c, 1-c]]`
— symmetric by construction, so it has exactly two behaviours at its ends: the sides stay
apart, or they swap. Between them it mixes. Now there are two numbers, one a side.
`crossfeed[0]` is how much of the *other* line the left is written from, `crossfeed[1]` the
same for the right, and `set_crossfeed` sets both, so every existing caller is unchanged and
the instrument keeps one axis.

The reach: at `(0, 1)` the left is written from its own repeats and the right from the left's,
so the left circulates and the right carries that same train a lap behind it with none of its
own. No symmetric setting reaches that — the symmetric matrix can give the sides different
*decays*, its side eigenvalue being `1 - 2c`, but it cannot give one side a train and the
other an echo of it.

The safety argument is unchanged, and the reason is why the generalisation was cheap. Each
side's written gain is still `(1 - c) + c == 1` times its own feedback, so the stability
criterion was never a property of the matrix being symmetric: it is a property of each *row*
summing to one, which a pair preserves. A corollary worth knowing when reaching for an effect
this cannot give: because the rows sum to one, no setting makes a signal leave the pair and
vanish. **A train that crosses once and is gone is not reachable, and should not be looked for
here.**

The instrument does not get the pair. `Settings` carries one `crossfeed` and resolves it to
`(c, c)`; an asymmetric figure is something the Dual Delay's panel offers and the Lab does
not, which is the first control to sit that way round.

### A delay's diffusion is not the network's turned down

`StereoDelay` had never diffused. The allpass primitives were all there, the FDN has used them
per line since the beginning, and `spring.rs` builds a whole tank from them without a network
in sight — nothing had ever been wired into a *delay's* feedback path. Five things had to be
settled, and two of them were not anticipated.

**Diffusion is a column of the continuum's own table, so it is not a second path.** ADR-0028's
founding regime table has four coordinates — line count, delay length, cross-coupling and
*diffusion* — and the delay occupies the two rows where the diffusion column reads "none".
Filling that column is movement along an axis the founding record already drew, so it is
neither a second signal path nor a mode switch.

The overlap is real and is recorded rather than denied. At 0.95 feedback and full diffusion a
delay *does* reach the mixing criterion, at 0.172 s for a 20 ms line and 1.467 s for a 160 ms
one. Undiffused it never does, at any time or feedback, so diffusion is what adds this and not
something already reachable. At 0.70 feedback — where a delay is actually used — nothing mixes
at any delay time, peaking at 0.63 to 0.80 echo density against the network's 1.0. So the
honest statement is that a short delay with a tail that rings for seconds becomes a small
reverb when it is diffused; that is the continuum's first row bending toward its last.

**The diffusers go between the read and the damping.** The loop was `damp → character → gain →
write`, and the network's own line is `delay → allpass ×D → damp → gain`. Matching it is right
for a stated reason rather than for symmetry: damping is the loss coming off the medium, the
character blocks are the electronics after it, the gain is the level going back on. A diffuser
is the *geometry* of the medium, so it belongs ahead of all three.

**It is its own control and not part of Character.** The character spine owns the in-loop
blocks and their order, and its axis is devices — a tape machine, an amplifier, a
bucket-brigade chip. A diffuser is not a device; it is the room the device is in, and the
continuum's table already makes diffusion a coordinate independent of the others. Folding it
into Character would tie it to a medium choice that has nothing to do with it. It is the first
in-loop block that is not a device.

**The ceiling is a third of the network's, and the precursor is why.** This is the useful half
of the measurement. A Schroeder section's impulse response begins with `-g` at **zero** delay,
so a chain of four passes `g^4` of its input through undelayed. With the loop-length correction
below, that straight-through copy lands a chain-length *ahead* of the repeat, where it is a
pre-echo. The network buries it under sixteen lines and a mixing matrix; one delay line has
nothing to bury it behind. Measured on a 400 ms repeat, with the control scaled against the
network's ceiling of 0.8:

| Coefficient | Pre-echo vs the repeat | Peak echo density |
|---|---|---|
| 0.16 | −30.0 dB | 0.772 |
| 0.32 | −15.8 dB | 0.767 |
| 0.48 | −7.1 dB | 0.772 |
| 0.64 | **+6.5 dB** | 0.751 |
| 0.80 | **+11.0 dB** | 0.709 |

Density is flat from 0.16 upward while the precursor rises about 6 dB per tenth of the control
and passes the repeat's own level at 0.64 — past which it is not a smear at all, it is the
repeat arriving early. **The entire top half of the network's range buys a delay nothing and
costs it the one thing a delay is for.** The ceiling is therefore 0.25, which lands the
precursor near −23 dB with the density within noise of the best figure anywhere in the sweep.
Lowering it fixed a second reading on the way past: the repeat period, taken from the
envelope's autocorrelation, had been reading short by exactly the chain's length at the top of
the range, because the precursor was the sharpest thing in the response and the statistic
locked onto it.

**The correction comes off the feedback read, not off the base time.** An allpass of order `M`
has mean group delay `M`, so four in the feedback path lengthen the loop by their summed
lengths and the repeats stop landing where the time knob says. The network only had to correct
its *decay* for that — nobody reads a line length off an FDN — but a delay states its time in
dotted eighths and has to correct the *timing*. Where the correction goes is the whole of
whether it works: shorten the base time and every output tap moves early with it, so the
spacing comes out right and the entire train leads the beat by the chain's length. Shorten only
the feedback read and the loop closes at `(T - G) + G`, which is `T` — the first arrival is at
`T` because it is read from the line and not from the loop, the second at `2T`, and the taps
never knew. Measured by energy centroid rather than by peak, because a diffused repeat is a
smear tens of milliseconds wide and its brightest sample wanders inside it.

**Lengths in milliseconds, capped against the delay time.** The network states its per-line
diffusers as fractions of their line's delay. That is right for lines of 23 to 127 ms, where a
third of one is still a smear, and wrong for a 600 ms delay, where a third is a second echo.
What a diffuser does is set by its length against the ear's fusion window, not against the loop
it sits in. Milliseconds do not fit at slapback times either: 42 ms of chain does not go into a
20 ms repeat, and a correction larger than the delay cannot be taken at all. One cap answers
both — a quarter of the delay time, summed — and it scales the whole chain down together rather
than special-casing the short end, so the smear stays proportionate to the repeat all the way
down. It is taken against the shorter of the two lines so both sides get one chain; per line, a
short side and a long side would smear differently and the cap would be heard as a width.

The chain is skipped entirely at zero amount, and it has to be: it costs about +100 % of the
delay's per-sample time, eight Schroeder stages against a baseline cheap enough for the doubling
to show. `../primitives/allpass/README.md` forbids bypassing a diffuser chain whose stages sit
at full length, because the chain then appears and disappears as the amount leaves zero. The
same arithmetic permits it here — the lengths scale from the interpolation floor, so by zero the
chain has shrunk to four two-sample stages and the bypass skips a tenth of a millisecond rather
than the thirty the input chain would have lost. `--bin diffusers` has the delay-side section.

### Offer a few cents of detune instead of a pitch shifter

A detune effect and a pitch shifter are the same mechanism — read a delay line at a rate
different from the write — and are not the same engineering problem. So: a few cents of detune,
opposite on each side, and not a pitch shifter.

**A real pitch shifter** has a read pointer that drifts and must be spliced back periodically,
and the splice is a discontinuity. Its rate is

```text
interval = window / |1 - ratio|
```

At nine cents the ratio is 1.0052, so the splice is about 190 times rarer than at an octave — a
figure that depends only on the detune, not on the window. Micropitch is tractable for exactly
that reason, and a shimmer is not a bigger number on the same control: it is where the artefact
this design hides becomes the entire problem.

**An equal-power crossfade** is wrong here. The two taps carry the *same* signal half a window
apart, so they are strongly correlated and their amplitudes add rather than their powers:
`sin² + cos² = 1` is flat, while `sin`/`cos` bulges 3 dB mid-crossfade. At multi-second
intervals that is a slow swell, which is more obvious than a wobble, not less.

**One shared phase, inverted, for the two sides** measured wrong: at 40 cents the downward side
came out at −40.90 against −40.00 asked. The downward rate is the *reciprocal* of the upward
one, `1/r`, not its mirror `2−r`; the two agree to first order and then diverge. The sides now
run independent phases.

The block is cheap and artefact-free in its intended range, and useless outside it. The 50 ms
window and 50 cent ceiling are what keep the splice rare; raising either forfeits the argument
above. `--bin cents` measures detune to within 0.053 cents from 1 to 50 cents, and `--bin ridge`
exists because zero crossings are the wrong instrument for a two-tap shifter — the tap-phase gap
moves where the summed waveform crosses zero without moving where its energy sits.

### A detune that sits still is a comb, so it drifts, and the pair drifts in opposition

A micropitch voice against a dry signal is two copies a fixed interval apart. The interval is
small by design, so over any short window the two are nearly in tune and what the ear gets is a
comb whose notches crawl. Fixed, that comb is a timbre: the ear finds it and holds on to it, and
the effect stops reading as a second player and starts reading as a filter. It is the oldest
complaint about cheap doublers and it is structural, not a tuning error. Real doubling does not
sit still — two takes of the same part wander against each other by a cent or two over seconds,
and that wander is most of why two takes sound like two players.

So the detune drifts. `set_detune_mod` gives the pair a depth in cents and a rate in hertz, and
the drift is folded into `step` — the amount the read pointer walks by, which *is* the pitch —
rather than applied beside it, so turning the depth off puts the component back exactly where
`set_side_cents` left it.

**Each side drifts in its own direction.** The wobble is signed by the sign of that side's own
cents, so a pair set to +8 and -8 with a depth of 1 travels +7..+9 and -7..-9. The pair widens
and narrows; it does not slide. A side set to no detune has no direction to lean and is left
alone, because a side whose whole setting is "not detuned" must not acquire one from a depth
knob. **The two sides drift in opposition**, half a cycle apart: two voices at the same point of
the same wobble are one voice twice as loud, which is the thing a doubler exists not to be.

It runs at control rate, one update per `MOD_STRIDE` samples. The detune is two `powf` to
recompute and the drift is a fraction of a hertz; per sample would be paying audio rate for a
control-rate quantity. The panel draws it from `Lfo` and the same sign handling the audio uses —
a picture drawn from its own idea of the waveform is a second implementation, and the first time
the two disagree the picture is the one that convinces.

The drift is bounded at half the detune range so a wobble cannot swing a side through zero. A
side that crossed over would change which way it leans mid-cycle, and the crossfade would hear
that as a jump rather than as a bend.

### A phaser needs a second kind of allpass

Nothing in the crate could reach a phaser. `primitives::allpass` held one allpass and it was
Schroeder's, which is a delay line: its notches are set by a length, so they sit evenly at `fs/M`
and there are hundreds of them. `Biquad` offered high-pass, low-pass and band-pass and no allpass
form. A phaser's notches are a handful, placed by where a phase crosses an odd half turn, and
swept by moving that crossing. No tuning of what existed produces them.

So `LatticeAllpass` joined the Schroeder one, and `phaser` is the cascade. Two sections are half
a turn at the break frequency and half a turn against the dry cancels, so `2n` sections summed
with their own input give `n` notches and sweeping the break walks them. Feedback is bounded by
the cascade being allpass: `W = X / (1 - g H)` and `|1 - g H| >= 1 - g`, so any `g` below unity
is stable whatever the stage count or sweep position, at a resonant peak of `1 / (1 - g)`.

**Reaching a phaser by tuning what exists** was ruled out by what the structures are, and
measured from both sides: `--bin phaser` reads the cascade at 0.35 to 0.42 comb coherence across
every stage count, against the Flange preset's 0.983 on the same figure at the same window. A
comb and an allpass cascade do not reach each other, which is the structural obstruction ADR-0029
requires. **A second-order allpass section per notch** would give one section per notch and a `Q`
to set how fast the phase swings; rejected for now, because the units worth copying are
first-order cascades and a `Q` is a control with no name in the vocabulary a phaser is asked for.
**Putting the first-order allpass in `primitives::filter`** was rejected because the property it
shares with the Schroeder allpass — unity magnitude at every frequency — is the one that
classifies it, and nothing in `filter` has it.

**The sweep's mix is a crossfade and the cascade's depth is not.** Vibrato is the sweep at full
wet, so that control has to reach a place with no dry in it; a cascade at full wet has no notches
at all, the notches being the interference. Two controls that look alike and are not.

**A null result worth recording, because the citation invites the opposite.** The textbook reason
to realise a swept allpass as a lattice is structural losslessness: a moving coefficient cannot
make it gain level, which a direct form does not guarantee. Measured, the two realisations agree
to three digits while the sweep stays under a few hertz. The direct form is a couple of per cent
up by twenty and half again by fifty, and above a few hundred the lattice is the worse of the two
— that regime being ring modulation rather than filtering. So the lattice is the right choice and
the margin is one order of magnitude, not the several the claim reads like. A core test cannot see
the difference at phaser rates, and `sweeping_the_break_does_not_move_the_level` says so rather
than implying it checks the realisation.

What the same bin shows is worth more: reading the sweep once per segment and **interpolating the
coefficient** rather than holding it cuts the error against a per-sample reference by fifteen to
thirty times at every rate tried. Segmenting at a fixed length rather than at the host's block
boundary is what makes the output independent of block size, which
`the_block_size_the_host_chooses_cannot_be_heard` holds bit-exactly.

### A harmonic tremolo is a second phase offset, not a second effect

A harmonic tremolo splits the signal into a low and a high half, modulates each against the other,
and puts them back together. What moves is the balance between the halves rather than the level,
so it is heard as a sweep in tone where a plain tremolo is heard as a pulse in loudness. It is the
Brownface circuit and it does not sound much like the thing it is named after.

That it needs a band split raised the question, band splitting being a second signal path. The
obvious readings were a mode switch on the Tremolo front end, or a front end of its own. It is
neither: it is one more control on the existing oscillator, a phase offset between the two bands,
in the same units and of the same kind as the offset between the two channels that was already
there.

```text
out = lp(x) * g(t) + hp(x) * g(t + band)
```

`band = 0` is a plain tremolo, `band = 180°` is a harmonic tremolo, and everything between is on
the axis. The crossover is a second knob and is inert while the offset is zero.

**Why this is one structure and not two.** The split is *complementary*: the low half is a
one-pole lowpass and the high half is `x - lp(x)`, which is a first-order highpass at the same
corner and reconstructs the input exactly. So at a band offset of zero the two halves take the
same gain and sum back to the signal — not approximately, but bit for bit, at any crossover. The
component steps the filter over outright at that setting, so
`a_band_offset_of_zero_is_exactly_the_tremolo_it_was` is exact rather than a tolerance. That is
the whole argument: no second oscillator, no second amplifier, no second output, and the zero end
of the new control is provably the old behaviour. A mode switch would have been two code paths to
maintain in order to reach a setting one knob already reaches.

It also lands the Tremolo panel on a shape it already had. **Stereo** is the offset between the
two sides; **Bands** is the offset between the two halves of the spectrum. Two offsets on one
oscillator, each with a plain tremolo at zero and a different named effect at half a turn.

**What this gives up.** The real circuit's two filters are *not* exactly complementary. They are
an RC lowpass and an RC highpass whose phase responses differ, and the error between them
contributes to the swooshiness the circuit is liked for — the bands do not merely trade energy,
they also partly cancel near the crossover. Exact reconstruction is chosen over that,
deliberately, because it is what makes the zero end provable rather than merely quiet. A pair
that nearly reconstructed would make the plain tremolo a signal that had been through a filter
pair and come back almost unchanged, and "almost" is the thing a mode switch exists to avoid. The
phase error is a candidate for a later control on the split itself; it is not a reason to have two
signal paths now.

The cost is one one-pole filter per channel, run only when the offset is non-zero, and `Tremolo`
is no longer only a gain — it owns a filter pair, so `prepare` and `reset` have something to do
that they did not have before.

### Ring modulation is one control with tremolo, and a second block all the same

Tremolo, amplitude modulation and ring modulation are the same arithmetic — the signal times a
carrier — at three carrier offsets. So the first question was whether a ring modulator is a
setting of `Tremolo` rather than a block of its own, and if not, exactly what stops it. Two things
had to be decided and they pull in opposite directions.

**One control surface, three regions.** The control really is one axis: there is nothing discrete
about a carrier's offset, and three plugins for three positions on it would be the mode switch
ADR-0029 exists to refuse. Both boundaries fall out of the gain law rather than being chosen:

```text
    g = (1 - depth) + depth * c,        c in -1 ..= 1
```

Its mean over a cycle is `1 - depth`, which is the share of the input that survives, so the input
tone is gone at `depth = 1` and that is ring modulation. Its minimum is `1 - 2 depth`, which
changes sign at `depth = 1/2`, so below a half the gain is an envelope and above it the signal
inverts for part of every cycle. The first boundary of the three is a *rate* and not a depth — an
envelope below the bottom of hearing is heard as the level moving and the same envelope above it
is heard as partials — so the names are volumes in the `(rate, depth)` plane, the way the
network's rooms are volumes in its own space, and `ringmod::region` is where a setting is asked
which one it stands in.

**And a second block, because the carrier has to be read once a sample.** Three things stopped
this being a wider range on `Tremolo`, in increasing order of how hard they are to work around:

1. `Tremolo` reads its oscillator four times a block and interpolates between the readings. That
   is right for a cycle hundreds of blocks long — a gain stepping at the block edge is a click
   that cost three commits — and it is nonsense for a cycle shorter than one block. A carrier read
   per block is not a slower carrier, it is the block length aliasing the carrier down to
   something nobody set.
2. A rate threshold choosing between the two paths inside one block would be a mode with no switch
   on the panel, and the gain law would step where the paths met.
3. **`Tremolo::set_depth` is a shipped parameter with a promise attached**: the gain lies inside
   `1 - depth ..= 1` and never exceeds unity, which the Tremolo's panel, presets and tests all
   rest on. A carrier through zero exists to break that promise, and the depth that first reaches
   silence there is a half of this one's. Widening it would re-map a control that saved projects
   already hold.

So the axis is continuous and the panel is one knob, and there are two blocks over one `Lfo`
behind it. The duplication is the carrier's offset arithmetic, which is one line.

**A separate Mix control** was rejected because it is Depth again: blending the dry against the
wet at `m` gives `(1 - m depth) + m depth * c`, the same law at depth `m * depth`, so a Mix knob
would be a second name for one control and a patch reachable two ways.
`a_blend_against_the_dry_is_this_control_again` is the arithmetic made checkable and
`the_panel_offers_no_blend_because_depth_is_the_blend` is what stops the knob reappearing.

**Nothing band-limits the product, and that is measured rather than assumed.** A sine carrier
cannot fold at any setting offered: the highest partial it can make is the carrier's ceiling above
the input, and that does not reach Nyquist at 48 kHz. Every other point on the shape axis gives
the carrier harmonics of its own, and those do fold — at the square end with a carrier near its
ceiling the folded energy reaches about 22 dB below the input tone, which is plainly audible.
That is left in rather than oversampled away, on three grounds: the sine end is provably clean,
the folding is the carrier's harmonics and not the product, and the player hears the result of a
knob they are holding. **This is the part of the record most likely to be superseded**: if
oversampling is added it should be for the shape axis at a high carrier and nothing else, and the
figures to beat are in `--bin sidebands`.

Three consequences are worth knowing. Tempo sync reaches one of the three regions — the fastest
division a host offers is near the bottom of hearing, so a synced carrier is a tremolo in time
with the track and cannot be the clangorous end, which
`a_synced_carrier_cannot_reach_the_clangorous_end` holds. The shape axis is a timbre control at
audio rate and an aliasing control at the same time, and nothing on the panel separates them.
And half a turn of carrier phase cancels on a mono sum, exactly, because the two sides' gains are
reflections of each other about the dry; the range reaches it deliberately, and
`half_a_turn_of_carrier_phase_cancels_in_mono` is where the cost is written down.

### Dispersion is its own structure, built from the stretched allpass

A helical spring carries dispersive waves: group velocity depends on frequency, so an impulse
arrives as a chirp rather than as an impulse. Every delay line in this design has **constant**
group delay — a delay plus a damping filter delays all frequencies equally — and `--bin
groupdelay` has long recorded the network as a flat mean with a large spread, which is a diffuse
field rather than a dispersive one. No coefficient of the network reaches dispersion, because it
is a different operator. So `spring.rs` is its own structure, built from the stretched allpass
and touching nothing in the FDN.

Two findings decided it, and the first was not the one expected.

**The diffuser is the wrong section.** `SchroederAllpass` sets its phase by a delay length, so
its notches sit evenly at `fs/M` and there are hundreds of them; cascading more of those builds a
denser comb, not a graded delay-against-frequency. So the proposed route — making the per-line
diffuser count a runtime value and grading the coefficients — does not reach the target however
long the cascade is made, and making that constant a runtime value would have changed the
structure every other front end shares for nothing.

**The lattice is also the wrong section, which cost a build.** A cascade of plain first-order
sections, graded across the band, does disperse — and it makes the *wrong chirp*. A spring has
two chirp series. The main one exists only below a transition frequency fC and has its maximum
group delay **at** fC, so lows arrive first and it ascends; the second is wideband with maximum
group delay at DC, so it descends, and it sits at least 30 dB down. A plain first-order allpass
is monotonic across the band, so a cascade of them can only make the second one. An interior
maximum is not a shape it has at any length or coefficient. That build shipped and play-testing
caught it: smeared, not springy, because the characteristic chirp was absent.

The section that works is a **stretched** allpass, `(a + z^-k)/(1 + a z^-k)`. The k-sample delay
folds the first-order curve into k lobes, placing a group-delay maximum at an interior frequency;
`k = fs / 2fC` puts it at the transition. Measured one pass: arrival climbs 3.2 ms at 300 Hz to
28.4 ms at 4.2 kHz and drops to 3.8 ms at 8 kHz, with chirp length growing 4.9 ms at 25 sections
to 25.2 ms at 100.

What the ticket called the real design work — the coefficient profile over the cascade index —
turns out not to be a profile at all. Every section shares one stretch and one coefficient; the
shape comes from the stretch, and grading was an answer to the wrong question.

This is the first time the one-structure stance was answered with "no" on a measured obstruction
rather than a suspected one, and the stance held: the obstruction was real, it was demonstrated
before the second path was built, and the second path shares the primitive rather than forking
the engine. A hundred sections per line stay out of Lab, Delay and Reverb.

## Retracted

### The tank is dual mono, and the physical answer was the wrong one

The first spring build summed the input to one tank and panned its three springs apart, on the
reasoning that a tank has one pickup and so one tank is what to model. That is true of a tank and
wrong for this plugin. A guitar part is mono; summing and then spreading meant it came back wide,
which an amplifier does not do, and the width was the same picture whatever was played, because it
came from the spring placement rather than from the signal.

So: two tanks, one per channel, running identical lengths and never meeting. A mono source gives
bit-identical outputs and a mono tail; a stereo source keeps its own image. It costs twice the
springs — 950 ns a stereo frame, about 4.6 % of one core at 48 kHz, since the cascade is the
expensive part — and nothing else in the chain doubles.

This is worth recording because the first version was defensible on physical grounds and still
wrong. The question "what does a real tank do" had a clean answer that did not settle the design,
and the one that did was "what does a guitarist plugging into this expect". Both reasonings are
legitimate; the second outranks the first when they disagree.

### A measurement can only falsify the hypothesis it encodes

The project's rule is measure, don't assert — and every figure taken for the first spring build
was real. The build was still wrong, because the figure chosen was a *slope*, and both chirp
series have a slope. "Does it disperse" was the wrong question; "which way, and where does the
group delay peak" was the right one. The test that now guards it asks for an interior maximum,
which no amount of the old structure can fake.

That error survived a full clean bar and shipped. Play-testing caught it. **The measurement
agreed with the design and both were wrong together, which is the failure mode a measurement
culture is least able to see.**
