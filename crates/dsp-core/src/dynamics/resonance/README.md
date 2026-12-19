# resonance

Finding the bands that ring. This is the half of a resonance suppressor that decides; no gain is moved here and nothing plays through it.

The question is not "what is loud here" but "what is loud here *for here*", so every figure given out is a **prominence**: decibels above the local spectral envelope, never a level. A spectrum's broad shape is a mix decision. A narrow peak standing proud of that shape, and still there when the music has moved on, is a resonance.

Four stages, and each one is a dial. The bank runs per sample because it is a filter; the three after it run once a block, a judgement about a spectrum having nothing to say at audio rate.

```text
    bank  ->  median across bins  ->  level - envelope  ->  one-pole hold  ->  threshold
    level      local envelope           prominence          persistence       and flag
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

## Decisions

### What it costs, and why that is one number

From `cargo bench -p dsp-bench --no-default-features --bench core -- resonance`, on an Apple M-series host:

| | bins | ns/sample |
| --- | --- | --- |
| sharpness 1 | 41 | 82 |
| sharpness 2 | 79 | 172 |
| sharpness 3, the default | 117 | 255 |
| sharpness 6 | 230 | 567 |
| order 1, 2, 4 at 117 bins | 117 | 167, 259, 541 |
| span 40 to 300 Hz | 20 | 42 |
| span 2 to 8 kHz | 37 | 80 |

2.1 to 2.2 ns a bin in every row, however the bins are arrived at. The median and the hold run once a block and vanish into the per-sample filtering, so **the bin count is the cost and there is no second thing to tune**.

At the defaults that is 255 ns a sample against 551 for the whole engine in the same run, so looking costs about half as much again as the instrument. Nobody should put one in a signal path without meeting that figure first, and the ways down are all the same way: fewer bins. A band-limited span is the cheapest of them, 40 to 300 Hz being a sixth of the price, which is the other reason `Analysis::span_hz` exists.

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

## References

- Glasberg and Moore, "Derivation of auditory filter shapes from notched-noise data", Hearing Research, 1990. The ERB law.
- Robert Bristow-Johnson, Audio EQ Cookbook. The bandpass sections the bank is built from.
- Zölzer, *DAFX: Digital Audio Effects*. Filter-bank analysis, and the time-frequency bound the window floor is an instance of.
