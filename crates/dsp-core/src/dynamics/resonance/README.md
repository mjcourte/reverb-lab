# resonance

Finding the bands that ring, and pulling them down. Both halves live here: `ResonanceDetector` decides and moves no gain, `Suppressor` is a cascade of bells over what it decided and is the only part a signal passes through. `Partials` is a third reader of the deciding half, naming the tonal partials among what it flagged, placing each to a fraction of a cent and following it from block to block.

The question the deciding half asks is not "what is loud here" but "what is loud here *for here*", so every figure given out is a **prominence**: decibels above the local spectral envelope, never a level. A spectrum's broad shape is a mix decision. A narrow peak standing proud of that shape, and still there when the music has moved on, is a resonance.

Four stages to the decision, and each one is a dial. The bank runs per sample because it is a filter; the three after it run once a block, a judgement about a spectrum having nothing to say at audio rate. The acting half steps once a block for the same reason.

```text
    bank  ->  median across bins  ->  level - envelope  ->  one-pole hold  ->  threshold
    level      local envelope           prominence          persistence       and flag
                                                                                 |
                 input ->  bell cascade  ->  output          per-bell gain  <-----+
                           one per erb          amount, speed, band
```

Closed ideas, and what closed them, are in `DEAD-ENDS.md`. The bank itself is `../../primitives/bank.rs`.

## The mathematics

### The Q law, and why it is frequency dependent

A bin's Q fixes two things at once, its bandwidth and its ring time:

```text
    B = f / Q,        ring ~ Q / (pi f) = 1 / (pi B)
```

so one Q across the spectrum is two wrong answers. At 10 kHz a Q of 30 is a 333 Hz skirt, wider than any resonance worth naming; at 100 Hz the same Q rings for 95 ms. The ear does not work that way either, so the bandwidth follows the ear:

```text
    erb(f) = 24.7 (1 + 0.00437 f)        Glasberg and Moore, 1990
    B(f)   = erb(f) / sharpness,    Q(f) = sharpness f / erb(f)
```

Near-constant in hertz below 500 Hz and proportional above it, which is the shape the problem has: what counts as narrow is narrow in hertz down low and narrow in cents up high. At sharpness 3 this is Q 3.5 at 40 Hz, 23 at 1 kHz and 27 at the top, drawn in `out/resonance-law.svg`.

It has a second property nobody designed in and which is worth keeping. A direct-form biquad is ill-conditioned when its poles crowd DC, and this law puts its **lowest** Q exactly there, so the bank never asks single precision for a pole it cannot hold.

### Centre spacing is the bandwidth, in both directions

Centres step by one bandwidth of the bin just placed. Stepping wider drops peaks between bins; stepping finer is the idea `dsp-measure/DEAD-ENDS.md` closes under "Stepping the centre frequency to get resolution", where adjacent readings become almost the same signal and a comparison between them returns nothing. Resolution comes from the filter's bandwidth and never from how finely the centres are stepped, so the spacing is derived and is not a caller's to set.

A consequence worth naming: the bank is `sharpness` bins to the auditory bandwidth everywhere, so a window of so many bins is the same width in auditory terms at 100 Hz as at 10 kHz.

### Cascading buys skirt, not bandwidth

`order` sections per bin, each at `sqrt(2^(1/n) - 1)` of the target Q, come to exactly the target bandwidth: the cascade reaches -3 dB where each section is -3/n dB. What it buys is the **skirt**, falling at `6n` dB an octave instead of 6, and rejecting a neighbour is most of a searchlight's job. `cascading_sections_steepens_the_skirt_and_leaves_the_bandwidth_alone` is the measurement.

### Sharpening the bank slows it down, and that is physics

A bin's level cannot settle faster than its own filter rings, and a level read over a window `T` from a bandwidth `B` holds about `2 B T` independent samples. Below one, the figure is mostly variance. So the window is floored at two ring times per bin, and

```text
    window >= 2 Q / (pi f)
```

which grows with sharpness in proportion. **A narrow searchlight and a quick one are the same request made twice, and the second cannot be granted.** At sharpness 3 the floor is 15 ms at 1 kHz; at sharpness 6, 32 ms. `a_sharper_bank_is_slower_to_report_what_it_finds` measures the rise time rising with it.

### Why a median, and why symmetric

The reference is a running **median** of the level curve, not a mean, because the bin being judged is inside its own window: a mean lets a peak raise the reference it is measured against, so a tall enough resonance hides itself. A median cannot be moved by one member of its window. It is also what `--bin ringing` already removes the damping tilt with, so the real-time detector and the offline measurement agree about what a trend is.

The hold is **symmetric**, which no dynamics detector here is, and the reason is the variance above. A band's excess fluctuates, the more so the sharper the bank. A hold that rises slowly and falls quickly settles toward the *minimum* of that fluctuation rather than its mean, so it reads a resonance several decibels low and worse the sharper the bank: the bias cancels the resolution the sharpening bought. Nothing is lost by being slow to let go, a detector still naming a resonance 150 ms after it stopped having cost nothing, and a suppressor wanting to come off faster owns its own release.

### A bell is designed to the width it is asked for, not to the width the cookbook gives it

A peaking biquad's Q describes its *analog* prototype, and the bilinear transform squeezes that prototype as the centre climbs toward Nyquist. A bell asked for `Q = f / B` therefore comes out narrower than `B`, and badly so:

| f / Nyquist | at 44.1 kHz | bandwidth as built |
| --- | --- | --- |
| 0.18 | 4 kHz | 5 % narrow |
| 0.26 | 5.7 kHz | 10 % narrow |
| 0.36 | 8 kHz | 20 % narrow |
| 0.51 | 11.3 kHz | 38 % narrow |
| 0.73 | 16 kHz | 67 % narrow, and no longer bell-shaped |

That is the cramping, and the two usual answers to it are oversampling and a matched transform, both a great deal of machinery. It has a closed form instead. The prototype whose edges land `wB` apart after the transform satisfies `sin(w0) / 2Q = tan(wB / 2)`, and the left side is the cookbook's own `alpha`, so the whole correction is one tangent at design time: `magnitude::bandwidth_q`. Measured after it, every row above reads its stated bandwidth to the precision of the measurement, and a bell's geometric centre sits within 7 cents of where it was asked for even at 0.73 of Nyquist.

**So the acting half needs no oversampling and no band limit**, and nothing here has to decide what counts as an audible resonance at the top of the span. The detection bank is a separate matter: its bandpasses carry the same warping, uncorrected, so a bin at 8 kHz is about 20 % narrower than its Q law claims. Every figure measured through it is self-consistent, and nothing above depends on the bank being the width it says, but it is not.

### A bell's gain cannot move faster than its band rings

The same bound the analysis window already obeys, applied to the gain. A band's level is only knowable over about a ring time, so a gain moving faster than that is following its sidechain's variance rather than the music. The floor is read off the **bell's** Q, because the sidechain that drives the gain is one bell wide and that is the width the level is actually read over:

```text
    floor(f) = Q_bell(f) / (pi f)
```

That is 11.0 ms at 40 Hz, 6.6 ms at 220 Hz, 2.4 ms at 1 kHz and 0.2 ms at 10 kHz. It falls as frequency rises because `Q / f` does, so **the high bands are quicker than the low ones without anybody setting a second figure**, which is the behaviour a suppressor wants and the shape the ear expects. `a_bells_gain_cannot_move_faster_than_its_band_rings` measures the ordering holding, at a sixteen-sample block, because at the suite's usual block the floors above 1 kHz are shorter than one block and the answer would be the block.

A gain driven by the sharp bank would be floored three times slower, 19.7 ms at 220 Hz and 7.2 at 1 kHz, which is the figure that used to be here.

### The release is asymmetric, and this is where the asymmetry belongs

The detector's hold is symmetric and `DEAD-ENDS.md` is why: an asymmetric hold biases every figure low, and worst where the detector is working hardest. Nothing is lost by a detector being slow to let go, because a suppressor wanting to come off faster owns its own release. This is that release. It is the longer of the two time constants at both ends of the Amount dial, 120 ms down to 8 ms against an attack of 80 ms down to 2 ms, because a suppressor that lets go as fast as it takes hold chatters on a note that is merely loud. Both fast ends sit under every band's ring-time floor, so at the top of the dial the floor is what binds and the asymmetry there is the one the floor has.

### A sinusoid's frequency is a closed form in two bins' levels

A bin's centre places a cut and does not place an oscillator: it is up to half a bin from what is in it, which is 25 to 115 cents at the defaults. But each section is the cookbook bandpass, the bilinear image of an analog prototype with its centre prewarped, so a bin of `n` sections has exactly

```text
    |H_k|^2 = (1 + Q^2 (t / t_k - t_k / t)^2)^-n,      t = tan(pi f / fs)
```

and for one sinusoid the level difference between bin `k` and a neighbour `j` fixes `(1 + u_j^2) / (1 + u_k^2)`. Clearing the denominators leaves a quadratic in `t^2`, and the sinusoid lies between `k` and its louder neighbour, which picks the root. One `powf`, one square root and one arctangent a partial, with no search and no assumption about the response's shape beyond what the coefficients say.

Two things make it exact rather than nearly so. The prewarp is in the formula, so the 20 % narrowing at 8 kHz noted above costs nothing here. And `t_k` and `Q` are read back from the **stored** coefficients, not the design values: with `a1` near -2, single precision moves a 60 Hz centre by a part in a thousand, a cent and a half, and an inversion has to invert the filter that ran.

This is not the bottom-octave bound below arriving at a different answer. That bound is about resolving a narrow band of *noise* from its neighbours, which takes a long look; a sinusoid in a known filter is a fit of one parameter, and two levels are enough.

## Decisions

### What looking costs, and why that is one number

From `cargo bench -p dsp-bench --no-default-features --bench core -- resonance`, on an Apple M-series host:

| | bins | ns/sample |
| --- | --- | --- |
| sharpness 1 | 41 | 87 |
| sharpness 2 | 79 | 176 |
| sharpness 3, the default | 117 | 267 |
| sharpness 6 | 230 | 592 |
| order 1, 2, 4 at 117 bins | 117 | 171, 273, 556 |
| span 40 to 300 Hz | 20 | 44 |
| span 2 to 8 kHz | 37 | 82 |

2.1 to 2.3 ns a bin in every row, however the bins are arrived at. The median and the hold run once a block and vanish into the per-sample filtering, so **the bin count is the cost and there is no second thing to tune**.

At the defaults that is 267 ns a sample against 558 for the whole engine in the same run, so looking costs about half as much again as the instrument. Nobody should put one in a signal path without meeting that figure first, and the ways down are all the same way: fewer bins. A band-limited span is the cheapest of them, 40 to 300 Hz being a sixth of the price, which is the other reason `Analysis::span_hz` exists.

### Four dials, and what each one trades

| Dial | Up | Down | Costs |
| --- | --- | --- | --- |
| `sharpness` | finds narrower resonances; every figure reads higher | broad humps read as well as narrow peaks | bins, and so time, in proportion; and response time by the ring-time floor |
| `span_erb` | the reference is the broad shape, so a narrow peak stands out | the reference follows the peak and nothing stands out | nothing, at the ends of the span where the window runs out |
| `threshold_db` | fewer false flags | shallower resonances found | the obvious trade, and the one to set last |
| `persistence_secs` | transients rejected without raising the threshold | quicker to report | response time, one for one |

`span_erb` is in auditory bandwidths and not in bins, which is what keeps it orthogonal to `sharpness`. In bins it would shrink in hertz every time the bank was sharpened, and the two dials would fight: on the first cut of this the figure for a Q=20 resonance *fell* between sharpness 3 and 8 for that reason alone, which read as a matched filter and was an artefact of the unit.

Sharpness and the span are fixed at `new`, because they decide how many bins there are. The threshold, the persistence and the focus band move between blocks.

### The focus band is not the analysis span

Two bands, and the difference matters. `Analysis::span_hz` is what gets **analysed** and sets the cost; `Sensitivity::focus_hz` is what may be **flagged** and costs nothing.

Narrow the focus to work on a trouble band and leave the rest alone. Every bin is still judged against the whole spectrum and only the verdict is restricted, and the prominence curve still carries every bin so a display shows all of it. Narrow the analysis span only to stop paying for bins nothing will ever act on, and know the price: a bin is judged against its neighbours, so taking the neighbours away puts the weakest judgement in the band at exactly the frequency the band was narrowed to.

### Detection is linked, on the mono sum

One bank, as the gate's detector is linked and for its reason: two banks are two judgements, and the suppressor this feeds would move one channel's band and not the other's, which lurches the image. A resonance in one channel alone is still found, 6 dB down, which `a_resonance_in_one_channel_is_found_by_the_linked_detector` pins.

### A bandpass bank and not a transform

Zero latency on a plugin that reports none, no dependency in the crate that is meant to have none, and the same method `--bin ringing` already measures ringing with, so the real-time and offline figures can be read against each other. `DEAD-ENDS.md` carries the argument against the transform.

### Prominence under-reads the peak, and that is not a fault to fix

A bin averages a resonance in with whatever else is in its bandwidth, so an 18 dB peak does not read 18 dB; it reads what its band holds. The figure is monotonic in depth and invariant to level, which is what a threshold needs, and the mapping from prominence to peak gain is a measurement rather than a design claim.

From `--bin resonance`, an 18 dB Q=40 resonance in noise, eight placements an octave, at the defaults:

| Band | Centre found | Prominence |
| --- | --- | --- |
| 63 Hz | -9 +-113 cents | 6.0 +-6.2 dB |
| 125 Hz | +38 +-35 | 9.4 +-2.9 |
| 250 Hz | -2 +-42 | 10.7 +-2.8 |
| 500 Hz | +2 +-34 | 11.3 +-1.5 |
| 1 kHz | -7 +-29 | 11.6 +-1.3 |
| 2 kHz | +4 +-27 | 11.7 +-1.6 |
| 4 kHz | -2 +-25 | 12.2 +-1.0 |
| 8 kHz | -2 +-25 | 12.4 +-1.4 |

So 18 dB reads as about 12, steady from 500 Hz up, and the centre is found inside a thirtieth of a semitone. A threshold here is a threshold in prominence and not in peak gain, and the table is the conversion.

### The bottom two octaves are under-resolved, and the bound says they must be

The 63 Hz row above is the one to read twice: 6.0 dB with a scatter of 6.2, and the centre anywhere within a semitone. It is not a bug. Sharpness 3 puts Q at 3.5 down there, which is a 17 Hz bin looking for a 1.6 Hz resonance, so almost all of what the bin reports is the noise beside the mode.

Resolving it needs sharpness near 16, and by the window floor that is a 0.4 s window: at 63 Hz there is no faster way to tell a 1.6 Hz band from its neighbours, because there is not enough of a cycle to look at. A low-frequency detector is a slow detector, necessarily, and a suppressor acting on room modes should be built knowing it rather than being tuned until it seems quick.

### What gets flagged that should not

From `--bin resonance`, flagged bins per block on material holding no resonance:

| Signal | 0.05 s | 0.15 s | 0.50 s |
| --- | --- | --- | --- |
| flat noise | 0.00 | 0.00 | 0.00 |
| a tilt from 700 Hz | 0.00 | 0.00 | 0.00 |
| transients, 8 a second | 0.55 | 0.00 | 0.00 |
| a held chord | 6.39 | 5.85 | 4.01 |
| a sweep, 200 Hz to 4 kHz | 6.66 | 8.37 | 0.42 |

Noise and a tilt are clean at every setting, which is the detector doing its first job: a smooth spectrum, however steep, holds nothing. **Transients are clean from the default persistence upward**, and that is what the dial is for; at 0.05 s they leak.

A chord and a sweep flag heavily, and should. Both really are narrow peaks standing above their neighbours, and no analyser can say otherwise, because nothing in the spectrum distinguishes a held note from a mode. The sweep falls to 0.42 at half a second only because it has moved on before the hold commits, which is the one handle there is. **What a suppressor should do about a sustained note is a decision for its own half**, not a detector setting, and a tuning that makes this table read zero everywhere has been tuned until it finds nothing.

### What the dials are worth

The shallowest Q=40 resonance at 1 kHz that gets flagged, from `--bin resonance`:

| | span 1.0 erb | 2.5 | 5.0 |
| --- | --- | --- | --- |
| sharpness 2, threshold 6 dB | 15.8 +-3.0 | 11.2 +-1.5 | 11.2 +-1.5 |
| sharpness 3, threshold 6 dB | 11.6 +-3.0 | 9.8 +-1.5 | 9.4 +-1.5 |
| sharpness 6, threshold 6 dB | 8.6 +-1.5 | 7.9 +-1.5 | 7.9 +-1.5 |

A span of one bandwidth is worse than useless and unstable with it: at sharpness 3 it misses two placements in eight outright, the reference having risen onto the peak. Past 2.5 the dial has spent itself, which is why that is the default. Sharpness is worth about 2 dB a doubling and is paid for in bins and in response time.

The threshold moves the floor roughly one for one: at sharpness 3 and span 2.5, 4 dB flags from 6.8 dB of peak gain, 6 dB from 9.8, and 9 dB from 14.2.

### One bell per auditory bandwidth, and the centres do not move

The acting grid is the deciding grid made coarser: a bell every `erb(f)` across the detector's span, which is about 39 bells over 40 Hz to 16 kHz against the detector's 117 bins. The spacing is derived for the reason `../../primitives/bank.rs` derives its own, that resolution comes from the filter's width and never from how finely the centres are stepped.

Fixed centres, and that is the decision. A handful of bells chasing the flagged peak is the conventional dynamic-equaliser shape and is fewer filters, but a bell whose centre moves while it is cutting is a notch sliding under the signal, and `DEAD-ENDS.md` has the argument. Nothing here retargets, so there is nothing to smooth and no rule about when a band may jump. It also means the composite response is the product of the sections, which `Suppressor::response_db_at` evaluates off the coefficients: a display draws the curve the filters have rather than a sum of what each was asked for.

### A bell takes the loudest bin inside it, not the average of them

The bins are finer than the bells by the detector's sharpness, so a bell holds three of them at the default. Taking the maximum prominence over the flagged ones, and not their mean, is worth measuring because it is the kind of choice that usually is not:

From `--bin suppress --resonance-q`, cut at full Amount:

| resonance | max | mean |
| --- | --- | --- |
| 24 dB at Q 20 | 12.1 dB | 9.3 dB |
| 24 dB at Q 60 | 13.0 dB | 12.5 dB |
| 24 dB at Q 150 | 11.8 dB | 9.3 dB |
| 12 dB at Q 20 | 3.2 dB | 1.1 dB |
| 12 dB at Q 60 | 1.5 dB | 1.5 dB |
| 12 dB at Q 150 | 0.3 dB | 0.3 dB |

So it is worth about 3 dB on a strong resonance and nearly triples the cut on a shallow one. The Q 60 rows say why, and the Q 150 row at 12 dB says where it stops mattering: a resonance that sits inside a single bin reads the same either way, and so does one shallow enough that a single bin is all that clears the threshold. Everything else spreads across bins at uneven prominence, which a mean dilutes against the quiet ones. **Every other test in the folder passes under either rule**, which is the reason the figures are here: without them the decision rested on nothing.

### The verdict is held, the amount is not

Two figures come off the detector and the suppressor reads both. `flagged` is the held excess with hysteresis on it, and it decides **whether** a bell cuts. `excess_db` is the same excess before the hold, and it decides **how much**.

Driving the amount from the held figure, which is the obvious thing to do and was done first, makes the release unreachable. The held figure falls on the persistence time constant, and the flag it sets goes out later still, so a bell's gain comes off on the detector's schedule whatever its own release is set to. Measured, a 220 Hz resonance at Amount 0.5:

| What | 90 % recovery after the resonance stops |
| --- | --- |
| Driven by the held figure, release 110 ms | 477 ms |
| The flag alone, for comparison | 357 ms |
| Driven by the instantaneous excess, same release | 344 ms |
| And with the release shortened to its floor | 203 ms |

The hysteresis is what makes this safe. The amount can now move at the release's speed, so something has to stop it chattering on a resonance that merely fluctuates, and that is the held verdict holding the bell engaged through the troughs.

### How fast a band can be acted on at all

A level estimate cannot be faster than its bin rings, and `../../primitives/bank.rs` floors each bin's window at two ring times for that reason. Sharpening the bank therefore slows everything read from it, by the ratio the sharpening was asked for:

| Sharpness | Bank window at 220 Hz | 90 % recovery, driven from the sharp bank |
| --- | --- | --- |
| 1 | 6.6 ms | 43 ms |
| 2 | 13.0 ms | 85 ms |
| 3, the default | 19.4 ms | 211 ms |
| 6 | 39.2 ms | 400 ms |

So the familiar multiband-compressor setting, a 10 ms release on a 200 Hz band for palm mutes, has no counterpart on the sharp bank and 200 ms is its floor. **That bound belongs to the bandwidth and not to the suppressor**, which is the opening the next section goes through: the figure a gain follows does not have to be read at the width the verdict was reached at.

### Timing from one bank, magnitude from another

The two things a gain needs are not the same measurement and do not want the same bandwidth.

- **Whether, and how much**, is a judgement about a peak against its neighbours. It needs a bin narrower than the resonance, which is what sharpness buys and what costs the time above. A bell-wide reading cannot make it at all: one bin is 132 Hz at 1 kHz, so a narrow resonance is averaged in with the band around it and reads as barely prominent. Driven that way the cut collapsed from 22.5 dB to 0.55.
- **When**, and **whether the band is still sounding**, is a question about one band's level over time. It wants the bandwidth the bell has, because that is the thing being cut, and at that width it can be answered in a couple of milliseconds.

So the suppressor runs a second bank of its own: sharpness one, which puts a bin on each auditory bandwidth and so lines the two grids up without either being told about the other, one section rather than the default's two because skirt steepness is what tells a resonance from its neighbours and this bank is not being asked to, and a 20 ms window. Magnitude comes off the sharp bank, timing off this one.

Its reading is turned into a **presence**, a share of the band's own recent loudest, rather than used as a level: the band it watches is one bell wide, so the figure it gives is not a prominence and must not be read as one. The reference rises instantly and falls over a second. Instantly, because a yardstick has to be set by the note that is sounding and not the one before it, and one that climbed on its own time constant opened late and added 40 ms to the onset; slowly, because that is what carries it across the gaps in a figure.

Measured at 220 Hz and full Amount, with the band at 150 to 350 Hz:

| | 1 dB | 3 dB | 6 dB | 9 dB |
| --- | --- | --- | --- | --- |
| Onset, from silence | 96 ms | 97 ms | 100 ms | 107 ms |
| Release, from full cut | 103 ms | 74 ms | 42 ms | 0 ms |

**The onset figure is 96 ms of waiting and then 11 ms of moving.** The waiting is the detector's persistence, and it is deliberate: the hold climbing past the threshold is what keeps a drum hit from arming a bell. Nothing in the suppressor can shorten it and nothing should. What the sidechain bought is everything after it, and the shape is now a gate rather than a ramp.

It is also only the first onset. The flag stays up through the troughs of a figure, so a band that has been named once is re-engaged at the sidechain's speed and not the detector's. Measured over 150 ms bursts at 220 Hz, time to 1 dB: 86 ms on the first, then 27 and 27. **Lookahead would buy the first burst of a passage and nothing else**, which is not worth a delay line on every band or a latency figure on the plugin.

### Depth is spent on what is brief

A resonance suppressor is at its most destructive on a note that is held. Twelve decibels out of a palm mute passes unnoticed because nothing is there long enough to miss; the same cut on a sustained note hollows the instrument, and on a chord it is the kind of damage that is only heard in the mix. So how long a band has been sounding sets how much of the depth it is allowed:

```text
    allowed(f) = 1 - sustained(f) * (1 - SUSTAINED_DEPTH)
```

where `sustained` rises over half a second of the band reading present and falls over 80 ms of it not. A band that will not stop keeps half the depth; everything shorter keeps all of it. The asymmetry is what makes it a law about sustain rather than about density: a figure of short notes energises its band again and again, and a symmetric measure accumulates through the gaps and reads a riff as a drone, which left 1.6 dB between held and brief where the law asks for 6. `a_held_resonance_is_cut_less_deeply_than_a_brief_one` measures the gap, over the last second of each so a held note is not credited with its own onset.

It is a decision and not a side effect, and that distinction is the reason the constant exists. The same halving arose first by accident, from the sidechain's reference sitting above its own scatter so that a steady tone read as only partly present. The accident was removed, by setting full presence below the reference by about the scatter, and the halving was then stated.

The cost is headroom. There is now no reserve above what is useful, so a resonance that needs more than 12 dB cannot be fully taken out in one pass, and the answer to one is a second instance rather than a hotter dial.

### What it costs, and why resting is free

From `cargo bench -p dsp-bench --no-default-features --bench core -- resonance`, on an Apple M-series host, at the default analysis and a stereo pair:

| | ns/sample |
| --- | --- |
| the detector alone, sharpness 3 | 263 |
| and a suppressor that has found nothing | 335 |
| every bell live, 40 Hz to 16 kHz | 498 |
| every bell live, 2 to 8 kHz | 351 |
| every bell live, 150 to 350 Hz | 356 |

Resting is no longer free. The sidechain is a second bank and it runs whether anything is found or not, because what it reads is how a decision about a band is timed and there is nothing to time until it has been read. Its 72 ns is close to the 86 the sharpness-1 bank costs on its own, which is what it is. The cascade on top is 163 ns for 39 bells on two channels, and a band costs about the same as the whole span at this width because a handful of bells is lost in the bank underneath it. Against the whole engine's 558 ns in the same run, looking and acting at the worst case is a little under one engine.

### Flat material comes through untouched, bit for bit

From `--bin suppress`, flat noise at every Amount, measured at 80 Hz, 250 Hz, 1 kHz, 4 kHz and 12 kHz: **0.00 dB moved at every setting and every frequency.** Not a tolerance. The detector finds nothing in a smooth spectrum however steep, so nothing is flagged, so no bell goes live, so the cascade is bypassed and the samples are the samples.

That is the specificity claim in its strongest form, and it is the one that decides whether the thing is usable: a mix with no resonance in it cannot tell the plugin is there.

### On real material it chases the notes, and the measurement cannot say otherwise

The honest result, and the limit of what this half can do alone. From `--bin suppress --wav` over two minutes of a high-gain rhythm take, band 150 to 350 Hz, judged throughout by a detector pinned at the default dials:

| Amount | deepest cut | worst prominence after | bells live a block |
| --- | --- | --- | --- |
| 0.0 | 0.00 dB | 10.22 dB | 0.0 |
| 0.2 | 1.99 | 9.89 | 1.3 |
| 0.4 | 4.33 | 9.50 | 1.2 |
| 0.6 | 6.84 | 9.11 | 1.1 |
| 0.8 | 9.18 | 8.85 | 0.9 |
| 1.0 | 11.48 | 8.63 | 0.8 |

The deepest cut falls short of the ceiling, and that is the sustain law: the loudest resonance on this take is partly a held note, so part of the depth is deliberately withheld from it. Eleven and a half decibels of cut buys 1.59 dB of flatness, spread evenly: 0.33, 0.39, 0.39, 0.26 and 0.22 dB across the five steps. The band does not go flat because what is prominent in 150 to 350 Hz on this material is largely the notes: they move, and the suppressor arrives late at a band that has changed. The bells live a block *falls* as Amount rises, which is the loop closing on itself, a deeper cut removing the prominence that was keeping the band flagged.

Sweeping the detector's persistence at Amount 0.5 barely moves the result, which is the split in `drive` showing up as a measurement: −0.10 dB of mean flattening at 0.05 s, −0.09 at 0.15, −0.08 at 0.30, −0.07 at 0.50, −0.06 at 1.00. Before the amount came off the instantaneous excess this dial dominated the figure, which was the symptom of a hold reaching the gain when it should only have been reaching the verdict. It still has the sign it had, because a short persistence does chase the notes, and **a flatter band is not the goal on this material**. The detector's own table already said no analyser can tell a held note from a mode, and the sustain law above is the suppressor's answer to that: it cannot tell them apart either, so it treats what is held more gently than what is not, whichever one it turns out to be.

### A partial is read to a fraction of a cent, and the bar was five

`Partials` takes a flagged bin that is louder than both its neighbours, so a tone's skirts count once, and reads it with `BinBank::sinusoid_hz`. Five cents above 500 Hz was the bar, the point below which an oscillator against its own source is heard as a chorus rather than a beat. From `--bin partials`, worst cents over eight placements an octave, a sine alone:

| Band | Bin centre | Parabola | Closed form |
| --- | --- | --- | --- |
| 63 Hz | 115.8 | 51.1 | 2.5 |
| 125 Hz | 61.1 | 6.8 | 0.6 |
| 250 Hz | 42.7 | 11.6 | 0.6 |
| 500 Hz | 38.1 | 7.0 | 0.2 |
| 1 kHz | 33.4 | 5.5 | 0.2 |
| 2 kHz | 32.0 | 5.2 | 0.0 |
| 4 kHz | 25.9 | 5.4 | 0.0 |
| 8 kHz | 27.1 | 6.8 | 0.0 |

The same under noise 14 dB above it reads 4.5 to 8.1 cents from 250 Hz to 1 kHz and 16 to 33 above, the noise inside a bin growing with its bandwidth. A *resonance* in noise reads 18 to 150 cents by every method, because a band of noise has no frequency to that precision; that is the suppressor's case and not a partial's. A reading settles inside five cents 43 ms after a tone starts at 1 kHz, 101 ms at 250 Hz and 256 ms at 63 Hz, which is two to four of the bin's ring times, and is the detector's persistence or less from 250 Hz up.

`DEAD-ENDS.md` has the parabola and the reading that blended in the quieter neighbour, which is also closed.

### Two partials closer than three bins read as one between them

The model is one sinusoid, and three levels cannot tell one from two that are close. At 1 kHz, two equal tones a semitone apart read 88 cents out and two semitones apart 200; three semitones and wider read within 0.6. A harmonic tone crowds the same way from above, since its partials are `f0` apart and bins widen with frequency: the closed form holds within 4 cents through the 6th harmonic of 82 and 110 Hz and through the 8th of 220 and 440 Hz, and is 120 to 210 cents out past that. It is where the ear stops resolving harmonics too, which is the ERB law agreeing with itself rather than a design result.

**Nothing in the levels says when this has happened**, and `DEAD-ENDS.md` has the two figures that were tried. Sharpness is the dial that moves the line, at the price of time that sharpening always costs.

### A reverb tail below a kilohertz has no steady pitch on the time a bin looks

A second of sine into the network at density 0.8 and T60 3 s, read in the tail. Two figures per reading, because the error against the source is two things: the reading against a reference sharing nothing with the bank, the power centroid near the partial under the bin's own window from a long transform, and that reference against the source, which is where the tail actually is. Worst cents over eight placements, modulation on:

| Band | Reading, 0.3 s | Reading, 1.0 s | Tail itself, 0.3 s | Tail itself, 1.0 s |
| --- | --- | --- | --- | --- |
| 125 Hz | 41.3 | 35.1 | 12.3 | 16.2 |
| 250 Hz | 21.2 | 12.6 | 7.6 | 8.5 |
| 500 Hz | 7.9 | 14.7 | 7.9 | 16.6 |
| 1 kHz | 4.6 | 4.0 | 7.9 | 8.3 |
| 2 kHz | 1.9 | 5.0 | 9.5 | 3.9 |
| 4 kHz | 1.4 | 9.1 | 3.8 | 3.0 |

From a kilohertz up the reading follows the tail to a few cents, and the tail is what has moved. Below it neither is steady: once the source stops the network rings at its modes, several of them inside one bin, beating, and a partial made of beating modes has a frequency that wanders on the 20 to 60 ms a bin looks over. Modulation off roughly halves both columns below 500 Hz. The reading column is one capture of one network and moved by more than the difference it would be used to rank between two variants of the reading, so it says what the tail is like and not which reading is better (ADR-0012).

The follower sees the same thing. Over a held four-note chord and a 110 Hz harmonic tone it holds every note with no re-acquisition, and a glide of eight semitones a second stays one partial; the same chord's tail holds 60 % of its notes and re-acquires 2.6 partials a second. **Anything driving an oscillator from a tail has to smooth over longer than a bin looks**, and that is the consumer's decision, not this reader's.

### What following costs

From `cargo bench -p dsp-bench --no-default-features --bench core -- resonance/(sharpness/3|partials)`, one run on an x86-64 host:

| | ns/sample |
| --- | --- |
| the detector alone | 451 |
| and the follower, nothing flagged | 460 |
| and the follower, every summit a partial | 540 |

Resting is inside the bench's run-to-run noise, so free. The worst case fills the follower to `MAX_PARTIALS` every block and costs a fifth of the detector, because the reading and the matching run once a block over the partials and never per sample.

## References

- Glasberg and Moore, "Derivation of auditory filter shapes from notched-noise data", Hearing Research, 1990. The ERB law.
- Robert Bristow-Johnson, Audio EQ Cookbook. The bandpass sections the bank is built from.
- Zölzer, *DAFX: Digital Audio Effects*. Filter-bank analysis, and the time-frequency bound the window floor is an instance of.
