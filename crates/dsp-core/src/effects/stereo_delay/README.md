# stereo_delay

A full stereo delay in its own right, not a pre-delay: two lines with taps, cross-feed, in-loop diffusion, damping and the character chain. `mod.rs` routes and carries the signal-flow diagram; `delay.rs` is the effect. It sits in front of the network, so turning the late level to zero leaves this behind rather than silence.

Diffusion is a column of the continuum's own table (ADR-0028) and not a second structure, which is the last decision below.

## The mathematics

### Cross-feed, and where the stability comes from

Two lines written from each other through a pair of coefficients:

```text
    [ w_l ]   [ 1 - c_l      c_l   ] [ f_l ]
    [ w_r ] = [   c_r      1 - c_r ] [ f_r ]
```

Each row sums to one, so each side's written gain is exactly its own feedback and the loop is stable whenever `feedback < 1`, at any pair. The guarantee is a property of the rows summing to one, not of the matrix being symmetric, which is why the pair cost nothing to generalise. The symmetric case has eigenvalues 1 and `1 - 2c`: mid is untouched by cross-feed and side is scaled by `1 - 2c`, so a symmetric setting can give the sides different *decays* but cannot give one side a train and the other an echo of it. `(0, 1)` can.

A corollary worth knowing before reaching for an effect this cannot give: because the rows sum to one, no setting makes a signal leave the pair and vanish. **A train that crosses once and is gone is not reachable here.**

### When the two lines hold the same samples

Written out, the two writes are

```text
  L = in + f_L (1 - c_l) + f_R c_l
  R = in + f_R (1 - c_r) + f_L c_r
```

whose coefficient vectors on `(f_L, f_R)` are `(1 - c_l, c_l)` and `(c_r, 1 - c_r)`. They are equal when

```text
  c_l + c_r == 1
```

and then, at equal times and equal feedback from a mono source, the two lines hold identical samples for ever. **`c_l = 0, c_r = 1` is the extreme case of that condition, not an escape from it**, which is the opposite of what the setting looks like: the symmetric case `c_l == c_r` is a different route to the same place, and a different *read* is the only thing that parts the two.

That is why a guard reading a preset's cross-feed pair cannot tell a dual patch from a mono one, which cost two presets (`dsp-plugins/src/front/DEAD-ENDS.md`).

### A tap's position is per channel and its image is not

A tap reads at `current[ch] * (1 + tap.spacing)`, which is per channel, while at full spread its image is `pan_gains(own + (tap.pan - own) * tap_spread)`, which ignores `ch` entirely. So with two different line times every tap is heard **twice, at one point in the image, at two different times**.

That is not a layout anyone would place; it is the smear a layout turns into when both ideas are set at once. The structure supports two times and a tap grid together and does not support them *well*, and the remedy is either a per-side column on the grid or two times held equal, which is a control-surface question rather than a component one (`dsp-plugins/src/front/README.md`).

### Matching two decay times across two delay times

Amplitude after `k` repeats is `g^k` at time `k * tau`, so two sides decay over the same span when `tau_l / ln(g_l) = tau_r / ln(g_r)`, that is

```text
    g_r = g_l^(tau_r / tau_l)
```

The shorter line repeats more often per second and so needs the higher feedback. For a quarter note against a dotted eighth the exponent is 0.75 exactly. Cross-feed mixes the two loops, so the matching holds exactly only while the sides are independent, which is the case it exists for.

### A symmetric cross-feed is invisible through a spread tap

The write is `line0 <- (1-c) f0 + c f1` against `line1 <- c f0 + (1-c) f1`, so the **sum** `f0 + f1` comes through untouched at every `c`: a symmetric cross-feed rotates the pair and preserves its sum. A tap at full spread places itself by panning what it reads, and what it reads is that sum. Two controls, one a rotation the other integrates away.

So cross-feed is live only where a tap is not reading the sum, which is spread at zero, or where the two sides disagree. An asymmetric pair changes the sum to `(1-c0+c1) f0 + (1-c1+c0) f1` and survives any amount of spread, which is why the Dual Delay's cross-feed is per side. Measured at 400 ms, 0.6 feedback and two taps hard apart, cross-feed 0 against 1: a symmetric pair moves the output by 0.000000 and an asymmetric one by 0.415282.

### The Schroeder section's precursor

```text
    H(z) = (-g + z^-M) / (1 - g z^-M)
```

The impulse response begins with `-g` at **zero** delay, so a chain of four passes `g^4` of its input straight through undelayed. With the loop-length correction below, that copy lands a chain-length *ahead* of the repeat, where it is a pre-echo. The network buries it under sixteen lines and a mixing matrix; one delay line has nothing to bury it behind, which is why a delay's diffusion ceiling is a third of the network's.

### The loop-length correction, and where it is taken

A stable allpass of order `M` has mean group delay `M`, so four in a feedback path lengthen the loop by their summed lengths. The network corrects only its *decay* for that, nobody reading a line length off an FDN; a delay states its time in dotted eighths and has to correct the *timing*.

Where the correction goes is the whole of whether it works. Shorten the base time and every output tap moves early with it: the spacing comes out right and the whole train leads the beat by the chain's length. Shorten only the feedback read and the loop closes at `(T - G) + G = T`, with the first arrival at `T` because it is read from the line and not from the loop, the second at `2T`, and the taps none the wiser.

### Why an in-loop quantiser sounds unlike an output one

The distinguishing quantity is the **absolute** noise energy per repeat, not the noise-to-signal ratio, whose rise as the tail decays proves nothing about either placement. A post quantiser's error is bounded by half a step whatever the signal does, so its noise energy is flat from the first repeat. An in-loop quantiser writes each pass's error into the delay, where it is read back, re-quantised and added to the next, so the noise accumulates toward a plateau of

```text
    1 / (1 - g^2)
```

above one pass's worth. That is what gives an early digital rack its grainy decaying tail, and what an output quantiser cannot imitate (`../../controls/character/README.md`). Repeat 1 is the input read straight back out and never passes through an in-loop quantiser, so it is bit-for-bit clean: a real characteristic of the placement, and the reason a ramp measured from repeat 1 is infinite.

## References

- Schroeder, "Natural Sounding Artificial Reverberation", JAES, 1962. The allpass section and its precursor.
- Dattorro, "Effect Design Part 1: Reverberator and Other Filters", JAES, 1997. In-loop allpass diffusion.
- Dattorro, "Effect Design Part 2: Delay-Line Modulation and Chorus", JAES, 1997. Interpolated delay reads.

## Decisions

### An output offset is a ping-pong with no cross-feed

The offset shifts where the output is read from while the feedback tap stays at the base delay time, so the loop length is unchanged: the train keeps its spacing and simply arrives later on that channel. With equal times and one channel offset by half the delay time the two interleave and stay interleaved, L at T, 2T, 3T against R at 1.5T, 2.5T, 3.5T.

That is a ping-pong pattern with no cross-feed at all, so each channel keeps its own echoes and it survives a mono sum differently from the cross-fed kind. Offsets must be non-negative, a negative output tap being acausal; offset the other channel instead.

### A ping-pong needs three things at once

Alternation requires all three of a mono source, feedback that goes **across** rather than to itself, and the signal entering **one side** to begin with. Cross-feed and a mono source are not enough: symmetric input makes the two lines identical and the result is mono. `Delay Input` supplies the third, and a test asserts repeats alternate sides one delay apart. Each of the three is checked separately, because dropping any one stops the alternation and it then looks like a bug in cross-feed when it is a bug in routing.

Two faults in ring separation have the same shape, both invisible to a level or decay measurement. An **undiffused side** component cannot cancel against a time-smeared mid, so it bleeds at -4.4 dB; an identical second diffuser chain, identical coefficients being what the cancellation depends on, puts it below -120 dB. And **contiguous** rings give one side all the short delays and the other all the long ones, a 1.69x level difference, where strided rings bring it to 5 %. `--bin ringpan` is the measurement.

### Cross-feed is a pair, because the sides need not agree

`crossfeed[0]` is how much of the *other* line the left is written from, `crossfeed[1]` the same for the right, and `set_crossfeed` sets both, so the instrument keeps one axis. The reach the pair buys is above: at `(0, 1)` the left circulates and the right carries that same train a lap behind it with none of its own.

The instrument holds the pair, since each of its delays is a `DelaySetting`, but the Lab's panel has one Cross knob and resolves it to `(c, c)`. An asymmetric figure is something the Dual Delay's panel offers and the Lab does not, which is the first control to sit that way round.

### A delay's diffusion is not the network's turned down

Diffusion is a column of the continuum's own table (ADR-0028): the founding regime table has four coordinates, and the delay occupies the two rows where the diffusion column reads "none". Filling that column is movement along an axis already drawn, so it is neither a second signal path nor a mode switch.

The overlap is recorded rather than denied. At 0.95 feedback and full diffusion a delay does reach the mixing criterion, at 0.172 s for a 20 ms line and 1.467 s for a 160 ms one, where undiffused it never does at any time or feedback. At 0.70 feedback, where a delay is actually used, nothing mixes at any delay time, peaking at 0.63 to 0.80 echo density against the network's 1.0. So a short delay with a tail that rings for seconds becomes a small reverb when diffused, which is the continuum's first row bending toward its last.

**The diffusers go between the read and the damping.** The loop's four stages are read off what each one stands for: a diffuser is the geometry of the medium, damping is the loss coming off it, the character blocks are the electronics after it, the gain is the level going back on.

**It is its own control and not part of Character.** The character spine's axis is devices, a tape machine or an amplifier or a bucket-brigade chip. A diffuser is not a device; it is the room the device is in, and the continuum's table already makes diffusion a coordinate independent of the others. It is the first in-loop block that is not a device.

**The ceiling is a third of the network's, and the precursor is why.** Measured on a 400 ms repeat, with the control scaled against the network's ceiling of 0.8:

| Coefficient | Pre-echo vs the repeat | Peak echo density |
|---|---|---|
| 0.16 | −30.0 dB | 0.772 |
| 0.32 | −15.8 dB | 0.767 |
| 0.48 | −7.1 dB | 0.772 |
| 0.64 | **+6.5 dB** | 0.751 |
| 0.80 | **+11.0 dB** | 0.709 |

Density is flat from 0.16 upward while the precursor rises about 6 dB per tenth of the control and passes the repeat's own level at 0.64, past which it is not a smear but the repeat arriving early. **The entire top half of the network's range buys a delay nothing and costs it the one thing a delay is for.** The ceiling is 0.25, which lands the precursor near −23 dB with the density within noise of the best figure in the sweep.

Lowering it also fixed a reading: the repeat period, taken from the envelope's autocorrelation, had been short by exactly the chain's length at the top of the range, the precursor being the sharpest thing in the response and the statistic locking onto it.

**Lengths in milliseconds, capped against the delay time.** What a diffuser does is set by its length against the ear's fusion window, not against the loop it sits in, so the network's fractions are wrong here: a third of a 600 ms delay is a second echo. Milliseconds do not fit at slapback times either, 42 ms of chain not going into a 20 ms repeat, and a correction larger than the delay cannot be taken at all. One cap answers both, a quarter of the delay time summed, scaling the whole chain down together rather than special-casing the short end. It is taken against the shorter of the two lines so both sides get one chain; per line, a short side and a long side would smear differently and the cap would be heard as a width.

The chain is skipped entirely at zero amount, and has to be: it costs about +100 % of the delay's per-sample time. `../../primitives/allpass/README.md` forbids bypassing a chain whose stages sit at full length, because the chain then appears and disappears as the amount leaves zero. The same arithmetic permits it here, since the lengths scale from the interpolation floor, so by zero the chain has shrunk to four two-sample stages and the bypass skips a tenth of a millisecond rather than thirty. `--bin diffusers` has the delay-side section.

### Two delays that trade feedback are one component, `DelayPair`

The Mega ran two delays from one feed, each reading the share of feedback the other routed to it a block earlier, and the Lab's early stage is now the same two delays. The exchange is the part that is easy to get wrong: it is double-buffered, because each delay reads what the *other* wrote, so the first delay's write must not land on the buffer the second has yet to read. Two copies of that would be two places to get it wrong, so it is a component here and both callers hold one.

It owns the delays and the buses and nothing else. How much of each delay is heard is the caller's, as a level is everywhere else: the Mega balances its engines with two smoothed levels, and the engine has one ramp per delay ahead of its own early level. `--bin taproute` measures the pair itself rather than a copy of its wiring.
