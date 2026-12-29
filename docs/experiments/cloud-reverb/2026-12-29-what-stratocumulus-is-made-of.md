# What Stratocumulus is made of

**2026-12-29**

Stratocumulus is one of the cloud reverbs in Fractal Audio's Axe-Fx III. It has a slow bloom, a smooth tail and a lot of movement. This asks which of its controls makes each of the three, and how near the Lab gets with settings alone.

## Material

An Axe-Fx III played and recorded over USB at 48 kHz, 24 bit, with only the reverb in the path. Each take has a bypassed partner recorded in the same pass, except 001's, which has the partner but also a live analogue input under its first two clicks. The controls as loaded are in [`data/stratocumulus-parameters.csv`](data/stratocumulus-parameters.csv). One short guitar phrase was recorded the same way. None of the audio is committed.

| Take | Setting |
| --- | --- |
| 001 | as loaded |
| 002 | modulation off |
| 003 | modulation off, early level at its -40 dB minimum |
| 004 | modulation off, late level at its -40 dB minimum |
| 005 | modulation off, late input mix 0 % |

## Method

```sh
cargo run --release -p dsp-measure --bin outboard -- --signals signals.wav
cargo run --release -p dsp-measure --bin outboard -- --wav <take> --bypass <its bypass>
cargo run --release -p dsp-measure --bin outboard -- --preset Overcast
```

[`data/takes.csv`](data/takes.csv) holds the figures. For 001 and 005 the click read is the third, to the right side only, because the first had other sound under it. That is the same click: the box sums its input, and a left click and a right click give one response to -76 dB.

## What each control does

**Movement is the modulation, all of it.** With it off, the response to a click on the left plus one on the right equals the response to both, to the recording's own noise floor, so nothing else in the box moves. With it on, a 1 kHz tone's tail spreads 12, 17 and 24 cents over four seconds, where the still network reads a flat 9 to 10. A spread that grows is what modulation inside a loop does.

**The bloom is the early section feeding the late one.** At 100 % late input mix the direct feed into the late network is exactly halved and the early section supplies the rest, spread out behind it. The level rises about 2 dB from the first arrivals to 400 ms. At 0 % the same arrivals come 6 dB louder, at the same times, and the level is highest at the start.

**The slow build-up is the late network's own.** It is fully dense at 792 ms with the early feed and at 662 ms without. The early section heard directly is 11 dB under the whole over its first 150 ms and gone soon after.

**The echo density control was already at its maximum**, so a sparse start is not a low density setting. Long lines are the likely cause, unconfirmed.

## How near the Lab gets

The Lab's Overcast is fitted to 001 with settings alone: early taps into the network through the send, density low on the spine, a slow line sweep.

| | Stratocumulus | Overcast | Cloud |
| --- | --- | --- | --- |
| First arrival | 153 ms | 154 ms | 106 ms |
| Echo density, 100 to 300 ms | 0.30 | 0.22 | 0.94 |
| Echo density, 300 to 800 ms | 0.77 | 0.78 | 1.01 |
| Pitch spread over four seconds | 12, 17, 24 cents | 13, 20, 23 cents | 5, 3, 5 cents |
| T60 at 250 Hz, 1 kHz, 4 kHz, 8 kHz | 10.3, 11.9, 4.9, 2.6 s | 12.3, 11.3, 7.6, 6.2 s | 17.3, 13.9, 9.0, 7.6 s |
| Width | -1.4 dB | -4.4 dB | -4.3 dB |

On the guitar phrase, level matched and wet, Overcast's octave-band levels sit 1.5 dB RMS from Stratocumulus's, from the playing to ten seconds into the tail. Cloud's sit 3.4 dB away.

Three gaps are left:

- **Width.** Overcast's is already at its maximum.
- **The decay's shape.** Stratocumulus shortens the bass and the treble together. Tone moves them in opposition, so no setting of it reaches both. The guitar hardly shows this, having little up there to decay.
- **Bloom against ringing.** More early feed is more bloom and more ringing, because a few coherent taps comb what the network is fed. Averaged over five sizes, ringing reads 24 % at a direct feed of 0.86 and a send of 0.14, and 28 % at the 0.70 and 0.25 the preset uses. Stratocumulus reads 19 %, on one draw.

## How far this can be trusted

- With modulation on, every figure is one pass, and another would differ. Those taken with it off repeat.
- The outside of a box does not fix its topology. This says what it does and not how it is built.
- The fit was made to one click and one phrase, and the phrase was also what chose Tone.

## What is still open

- Whether the four cloud types are one algorithm at four settings. Loading a second type, setting every value to match and running `--null` on the two takes would settle it.
- Whether a diffuser on the early feed would give the bloom without the ringing. The early delays have one, but only inside their feedback loop.
