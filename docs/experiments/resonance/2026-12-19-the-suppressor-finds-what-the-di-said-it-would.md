# The suppressor finds what the DI said it would

**2026-12-19**

The acting half exists now, so the take behind [a rig against its own DI](2026-12-19-a-rig-against-its-own-di.md) can be put through it rather than only measured. That note left open whether the band the differential pointed at is a band worth acting on. It is, and the two methods agree without either being told about the other.

## Material

The same high-gain rhythm guitar take as the earlier note, 288 s, mono, 24 bit, 44.1 kHz. Not committed. Only the rig recording is used here, and only two minutes of it, from 10 s to 130 s, which clears the 7 s of digital silence at the head and stops short of the silent gap from 152 to 156 s. The DI is not used.

## Method

```sh
cargo run --release -p dsp-measure --bin suppress -- --wav "<the rig>" \
  --low 150 --high 350 --amount 0.5 --start 10 --length 120 \
  --csv docs/experiments/resonance/data/suppress-rig-cut.csv
```

Defaults otherwise: sharpness 3, order 2, span 2.5 erb, threshold 6 dB, persistence 0.15 s, Speed neutral. 41 bells. The band acted on is 150 to 350 Hz, the region the received wisdom accuses.

The judging detector is pinned at the default dials whatever the suppressor was driven with, and that is not a detail. The first cut of this let the judge inherit the dial under test, and the persistence sweep below then reported the band getting flatter the harder it was held, which is backwards: the judge had stopped looking for what it had stopped being told to find. The conclusion reversed when the yardstick was fixed.

Per-bell mean cut is in [`data/suppress-rig-cut.csv`](data/suppress-rig-cut.csv).

## What it did

Four bells out of 41 moved at all, and two of them did nearly all of it. A bell is one auditory bandwidth wide, so each covers rather more than its centre suggests:

| bell | covers | mean cut | share of the work |
| --- | --- | --- | --- |
| 176 Hz | 154 to 198 Hz | -1.58 dB | 34.2 % |
| 220 Hz | 196 to 244 Hz | -2.41 dB | 52.2 % |
| 268 Hz | 242 to 295 Hz | -0.54 dB | 11.8 % |
| 322 Hz | 292 to 352 Hz | -0.08 dB | 1.8 % |

**That is the earlier note's finding reached from the other direction.** The differential said the chain *adds* prominence at 168 to 212 Hz and *flattens* it at 261 to 316 Hz. The suppressor has no access to the DI, no access to the differential, and is driven only by prominence against a running median of the rig recording alone. It put 86 % of its work in the two bells bracketing the region the differential called the rig's own contribution, and 14 % in the two covering the region the differential said the chain had already flattened.

Two methods sharing no arithmetic, agreeing on the structure inside a 200 Hz window, is a good deal stronger than either alone. The differential needed a partner recording and could only speak about a take as a whole; this needed neither and works per block.

## What Amount is worth here

| Amount | deepest cut | worst prominence after | bells live a block |
| --- | --- | --- | --- |
| 0.0 | 0.00 dB | 10.22 dB | 0.0 |
| 0.2 | 4.80 | 9.37 | 2.5 |
| 0.4 | 9.60 | 8.75 | 2.2 |
| 0.6 | 14.40 | 8.49 | 1.9 |
| 0.8 | 19.20 | 8.39 | 1.7 |
| 1.0 | 24.00 | 8.37 | 1.5 |

`worst` is the 99th percentile of prominence across bins and blocks, which is where a deep cut on a few bands for part of a take shows up at all. A mean over the band moves by a fifth of a decibel across the whole dial and says nothing.

Twenty-four decibels of cut buys 1.85 dB of flatness, four fifths of it spent by Amount 0.4. Against synthetic material the same dial takes a 24 dB resonance from 13.4 dB of prominence down to 2.8, so the shortfall is the material.

The reason is in the last column, which *falls* as Amount rises. What is prominent in 150 to 350 Hz here is largely the notes. They move; the detector needs its persistence to see one and the bell needs a ring time to act, so a deeper cut removes the prominence that was keeping the band flagged and the thing spends the take arriving late at a band that has already changed. The loop closes on itself.

## What this does not settle

**Whether a flatter band is the goal at all.** Sweeping the detector's persistence at Amount 0.5, against the pinned yardstick, flattens the band *less* the longer it is held: 1.97 dB at 0.05 s, 1.62 at 0.15, 1.20 at 0.30, 0.95 at 0.50, 0.59 at 1.00. Read the right way round, the setting that makes the number look best is the one acting hardest on the music, because a short persistence is exactly what lets it chase individual notes. So the number is not the thing to tune toward, and nothing measured here can tell a cabinet mode from a palm-muted root. The detector's own record already says no analyser can. What a suppressor should do about a sustained note is still undecided, and nothing here decides it.

**Whether 176 and 220 Hz are a cabinet resonance.** The agreement above says the chain is responsible for what is there. It does not say what the chain did. Distortion generates harmonics, so a peak around 220 Hz is as consistent with a lifted second harmonic as with a cabinet mode. Separating them needs a swept measurement of the cabinet alone, which is a different recording.

**Whether it sounds better.** Nothing here was listened to. `--out-wav` renders the treated take, and until somebody plays it against the original this note is numbers about numbers.

## What came out of it

Asking whether a bell at the top of the span was the width it claimed found that it was not, by 67 % at 16 kHz against this take's 44.1 kHz rate. That became a decision rather than an observation and has moved to `crates/dsp-core/src/dynamics/resonance/README.md`, with the two rejected answers to it, oversampling and band limiting, in the `DEAD-ENDS.md` beside it.

## What has moved since

Every figure above was taken with the depth ceiling at 24 dB. It is 12 dB now, because a sweep at 24 spent four fifths of its effect by Amount 0.6 and left the rest of the dial doing nothing a player could hear. Re-run against the same two minutes of the same take at full Amount, the worst prominence falls 10.22 to 8.81 dB rather than to 8.37, and the share of the work in the two bells bracketing the DI's band is 87 % rather than 86 %. The reading this note was written to get is unchanged; only how deep the dial can go is. `crates/dsp-core/src/dynamics/resonance/README.md` carries the current sweeps.
