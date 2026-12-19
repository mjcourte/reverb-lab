# resonance

Finding the bands that ring, and pulling them down. Both halves live here: `ResonanceDetector` decides and moves no gain, `Suppressor` is a cascade of bells over what it decided and is the only part a signal passes through.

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

The same bound the analysis window already obeys, applied to the gain. A band's level is only knowable over about a ring time, so a gain moving faster than that is following the detector's own variance rather than the music. The floor is read off the **detector's** Q and not the bell's, because the detector is the slower of the two and is therefore what binds:

```text
    floor(f) = Q_detector(f) / (pi f)
```

At sharpness 3 that is 38 ms at 40 Hz, 30 ms at 1 kHz and 7 ms at 10 kHz. It falls as frequency rises because `Q / f` does, so **the high bands are quicker than the low ones without anybody setting a second figure**, which is the behaviour a suppressor wants and the shape the ear expects. `a_bells_gain_cannot_move_faster_than_its_band_rings` measures the ordering holding.

### The release is asymmetric, and this is where the asymmetry belongs

The detector's hold is symmetric and `DEAD-ENDS.md` is why: an asymmetric hold biases every figure low, and worst where the detector is working hardest. Nothing is lost by a detector being slow to let go, because a suppressor wanting to come off faster owns its own release. This is that release. It is the longer of the two time constants at both ends of the Amount dial, 400 ms down to 30 ms against an attack of 80 ms down to 2 ms, because a suppressor that lets go as fast as it takes hold chatters on a note that is merely loud.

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

Not a preference, and not reachable by shortening anything in the suppressor. A level estimate cannot be faster than its bin rings, and `../../primitives/bank.rs` floors each bin's window at two ring times for that reason. Sharpening the bank therefore slows the release, by the ratio the sharpening was asked for:

| Sharpness | Bank window at 220 Hz | 90 % recovery |
| --- | --- | --- |
| 1 | 6.6 ms | 43 ms |
| 2 | 13.0 ms | 85 ms |
| 3, the default | 19.4 ms | 211 ms |
| 6 | 39.2 ms | 400 ms |

So the familiar multiband-compressor setting, a 10 ms release on a 200 Hz band for palm mutes, has no counterpart here at the default sharpness and is not a target. 200 ms is the floor, and the honest fast end is "as fast as the band can be measured", which `RELEASE_SECS` reaches by putting its fast end under every band's ring-time floor so the floor is what binds.

**The attack is lagged the same way and more, and that half is not addressed here.** The amount comes off the instantaneous excess, but a bell cannot cut until `flagged`, and that gate is the *held* value climbing past the threshold. Measured at 220 Hz and Amount 0.5, the flag turns on at 125 ms and the cut reaches nine tenths of its depth at 165 ms, against the 20 ms the attack law and the ring-time floor between them would suggest:

| Persistence | Flag on | Cut at 90 % |
| --- | --- | --- |
| 0.15 s, the default | 125 ms | 165 ms |
| 0.05 | 77 ms | 117 ms |
| 0.02 | 56 ms | 109 ms |

Two things follow. The asymmetry the constants describe is not the one the thing has: 165 ms of attack against about 210 of release is nearly symmetric, where the figures say three to one. And a palm mute's burst is of the same order as the lag, so on the material this was built for the suppressor catches the tail of each event rather than the event. Most of that lag is deliberate, since persistence is what keeps a drum hit from tripping the flag, so shortening it is a trade and not a fix.

### Amount at zero is a bypass, not a flat cascade

A bell at 0 dB has `b0 = 1` and `b1 = a1` and `b2 = a2`, so its response is exactly flat. Its arithmetic is not: the difference equation sums those terms in order and the intermediate rounds, worst where the poles crowd DC. Against a half-scale signal one flat bell leaves -74 dB of residue at 40 Hz, -101 dB at 1 kHz and -126 dB at 12 kHz, stationary rather than growing. Thirty-nine of them in series would put a floor under a plugin that is doing nothing.

So at rest the cascade is not run at all, and `at_amount_zero_the_suppressor_returns_the_signal_it_was_given` compares samples rather than levels. A bell also drops out of the cascade the moment its cut is shallower than a hundredth of a decibel, which is what makes the cost follow the work; its state is **not** cleared when it goes, because a flat bell holds `x1 == y1` and `x2 == y2` and that equality is what makes it transparent again whenever it comes back. Zeroing it would restart the bell with a step of nearly the whole sample.

### The band bounds are the suppressor's own, with a shoulder

They are not the detector's `Sensitivity::focus_hz`. That is a hard edge on the verdict, so a bound built on it would hand full depth to a bell just inside and none to its neighbour, and a player dragging the dial would hear the sound jump rather than open. The bound here carries a raised-cosine shoulder one bandwidth wide inside it, and the detector is left judging the whole spectrum.

A bell whose shoulder has reached zero holds unity and stays out of the cascade, so the cost of the thing follows the width of the band rather than the width of the span. The shoulder is narrow in absolute terms, 29 Hz at 1 kHz, so what it buys is continuity and not a gentle feel: `moving_a_bound_across_a_resonance_opens_the_cut_without_a_step` tests it as continuity is tested, by refining the sweep and watching the largest step shrink in proportion. A hard edge keeps its full-depth jump at every resolution.

### What Amount is worth, and where it stops being worth anything

From `--bin suppress`, a Q 20 resonance in noise at 1 kHz, band 500 Hz to 2 kHz. `worst` is the 99th percentile of prominence across bins and blocks afterwards, which is where a cut on a few bands for part of a take shows up at all; the mean beside it says the rest of the band was left alone.

| Amount | depth | cut, 24 dB resonance | worst after | cut, 12 dB resonance | worst after |
| --- | --- | --- | --- | --- | --- |
| 0.0 | 0 dB | 0.00 dB | 13.43 dB | 0.00 dB | 8.49 dB |
| 0.2 | 2.4 | 2.49 | 11.97 | 1.00 | 7.72 |
| 0.4 | 4.8 | 4.97 | 10.50 | 1.98 | 6.95 |
| 0.6 | 7.2 | 7.36 | 8.99 | 2.82 | 6.36 |
| 0.8 | 9.6 | 9.44 | 7.57 | 3.26 | 5.99 |
| 1.0 | 12.0 | 11.26 | 6.38 | 3.50 | 5.72 |

The two columns are the knee. A 24 dB resonance reads far enough past the threshold to hold the knee wide open, so its cut *is* the depth and nothing else; a 12 dB one sits inside the knee and the dial's shape is visible, 3.5 dB of cut for 12 dB of depth at the top. The mean prominence in the band, not shown, falls from 1.75 dB to 1.02 dB.

**Every part of the dial is worth about the same.** The band keeps getting flatter all the way to the top: the worst prominence falls by 1.5, 1.5, 1.5, 1.4 and 1.2 dB across the five steps, so there is no setting past which turning it up buys nothing. That is what the ceiling buys and it is the whole reason for the figure. A ceiling of 24 dB measured here first, and it spent four fifths of the effect by Amount 0.6: the last third of the travel deepened the cut and left the band no flatter, which is a third of a dial that does nothing a player can hear.

The cost is headroom. There is now no reserve above what is useful, so a resonance that needs more than 12 dB cannot be fully taken out in one pass, and the answer to one is a second instance rather than a hotter dial.

### What it costs, and why resting is free

From `cargo bench -p dsp-bench --no-default-features --bench core -- resonance`, on an Apple M-series host, at the default analysis and a stereo pair:

| | ns/sample |
| --- | --- |
| the detector alone, sharpness 3 | 267 |
| and a suppressor that has found nothing | 267 |
| every bell live, 40 Hz to 16 kHz | 747 |
| every bell live, 2 to 8 kHz | 421 |
| every bell live, 150 to 350 Hz | 318 |

The first two rows are the same number, which is the bypass working: a suppressor over material with no resonance in it costs what looking costs and nothing more. The worst case is 480 ns over the detector for 39 bells on two channels, and a band is cheaper in proportion to its width, 51 ns over resting for 150 to 350 Hz. Against the whole engine's 558 ns in the same run, looking and acting at the worst case is about one and a third engines.

### Flat material comes through untouched, bit for bit

From `--bin suppress`, flat noise at every Amount, measured at 80 Hz, 250 Hz, 1 kHz, 4 kHz and 12 kHz: **0.00 dB moved at every setting and every frequency.** Not a tolerance. The detector finds nothing in a smooth spectrum however steep, so nothing is flagged, so no bell goes live, so the cascade is bypassed and the samples are the samples.

That is the specificity claim in its strongest form, and it is the one that decides whether the thing is usable: a mix with no resonance in it cannot tell the plugin is there.

### On real material it chases the notes, and the measurement cannot say otherwise

The honest result, and the limit of what this half can do alone. From `--bin suppress --wav` over two minutes of a high-gain rhythm take, band 150 to 350 Hz, judged throughout by a detector pinned at the default dials:

| Amount | deepest cut | worst prominence after | bells live a block |
| --- | --- | --- | --- |
| 0.0 | 0.00 dB | 10.22 dB | 0.0 |
| 0.2 | 2.40 | 9.76 | 1.7 |
| 0.4 | 4.80 | 9.29 | 1.6 |
| 0.6 | 7.20 | 8.99 | 1.4 |
| 0.8 | 9.60 | 8.71 | 1.4 |
| 1.0 | 12.00 | 8.47 | 1.4 |

Twelve decibels of cut buys 1.76 dB of flatness, spread evenly: 0.46, 0.47, 0.30, 0.28 and 0.24 dB across the five steps. The band does not go flat because what is prominent in 150 to 350 Hz on this material is largely the notes: they move, and the suppressor arrives late at a band that has changed. The bells live a block *falls* as Amount rises, which is the loop closing on itself, a deeper cut removing the prominence that was keeping the band flagged.

Sweeping the detector's persistence at Amount 0.5 now barely moves the result, which is the split in `drive` showing up as a measurement: −0.13 dB of mean flattening at 0.05 s, −0.11 at 0.15, −0.10 at 0.30, −0.09 at 0.50, −0.07 at 1.00. Before the amount came off the instantaneous excess this dial dominated the figure, which was the symptom of a hold reaching the gain when it should only have been reaching the verdict. It still has the sign it had, because a short persistence does chase the notes, and **a flatter band is not the goal on this material**. The detector's own table already said no analyser can tell a held note from a mode. What a suppressor should do about one is still not decided, and nothing above decides it.

## References

- Glasberg and Moore, "Derivation of auditory filter shapes from notched-noise data", Hearing Research, 1990. The ERB law.
- Robert Bristow-Johnson, Audio EQ Cookbook. The bandpass sections the bank is built from.
- Zölzer, *DAFX: Digital Audio Effects*. Filter-bank analysis, and the time-frequency bound the window floor is an instance of.
