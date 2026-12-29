# Wide, and short at both ends

**2026-12-29**

[What Stratocumulus is made of](2026-12-29-what-stratocumulus-is-made-of.md) left two gaps no setting reached: width, and a decay short in the bass and the treble at once. This is what closing them took and what it bought. The takes are the same ones.

## Method

```sh
cargo run --release -p dsp-measure --bin outboard -- --preset Overcast
```

The band levels on the guitar, the mono fold and the fits came from a scratch harness that is not committed. [`data/wide-and-short.csv`](data/wide-and-short.csv) holds the figures.

## Width

**The hardware's extra width is one gain on the side.** Its side sits about 3 dB higher against the mid than Overcast's, much the same in every octave from 250 Hz up and from the first 150 ms to the fifth second. Nothing about it needs a frequency or a time.

It loses 2.4 dB folded to mono. Overcast, widened to match, loses 2.3 dB, against 1.3 before.

## Decay

| Free in the fit | Error against the hardware, RMS over seven octaves |
| --- | --- |
| Decay and Tone | 34 % |
| and the bass multiply and its crossover, damping at 7 kHz | 10 % |
| and the damping | 4 % |
| Decay, Low Decay and High Decay, the crossover left on Tone | 5 % |

**The hardware throbs as much as the fit does.** It reads 9.2 % over the first five seconds and the matched network 9.3 %.

Read over the whole decay, the 8 kHz octave still rings 4.7 s against 2.6.

## On the guitar

RMS distance from Stratocumulus across seven octaves, from the playing to ten seconds into the tail:

| Passage | Overcast from settings alone | Overcast wide and short |
| --- | --- | --- |
| 16 to 30 s, which the first fit was made on | 1.5 dB | 1.7 dB |
| 2 to 4.5 s, which it was not | 2.0 dB | 1.4 dB |

The gain on the second passage is the bass ten seconds after the playing stops, where the first fit was 5 to 6 dB too loud. The two passages disagree, so this is not proof that the closer decay is nearer on every phrase.
