# A rig against its own DI

**2026-12-19**

What does the amplifier and cabinet add, as distinct from what the player played? A DI of the same performance answers it, because the note content is identical and everything that differs is the chain.

The received wisdom for high-gain rhythm guitar is that the trouble sits in 150 to 350 Hz, and that the fix is a multiband compressor or a dynamic equaliser holding that region down through the palm-muted notes. This asks whether the detector agrees.

## Material

A high-gain rhythm guitar take, 288 s, mono, 24 bit, 44.1 kHz, and a DI of the same performance at the same length. Not committed. The take has 7 s of digital silence at the head and another silent gap from 152 to 156 s.

## Method

```sh
cargo run --release -p dsp-measure --bin resonance -- --wav "<the DI>"  --csv docs/experiments/resonance/data/di-mean.csv
cargo run --release -p dsp-measure --bin resonance -- --wav "<the rig>" --csv docs/experiments/resonance/data/rig-mean.csv
```

Detector defaults: 40 Hz to 16 kHz, sharpness 3, order 2, span 2.5 erb, threshold 6 dB, persistence 0.15 s. 117 bins. The figure compared is `mean_prominence_db`, the mean over the take of how far each bin stood above its own local spectral envelope, differenced as rig minus DI.

Prominence rather than level is what makes the comparison possible at all: the two recordings are nowhere near the same loudness, and prominence does not move when a signal does.

## What the chain adds, and what it flattens

| Adds | dB | | Flattens | dB |
| --- | --- | --- | --- | --- |
| 2642 Hz | +1.15 | | 297 Hz | -1.91 |
| 2542 Hz | +1.00 | | 279 Hz | -1.66 |
| 698 Hz | +0.82 | | 261 Hz | -1.53 |
| 2745 Hz | +0.74 | | 316 Hz | -1.50 |
| 182 Hz | +0.73 | | 70 Hz | -1.42 |
| 731 Hz | +0.67 | | 5802 Hz | -1.37 |
| 2446 Hz | +0.61 | | 5593 Hz | -1.31 |
| 168 Hz | +0.60 | | 5391 Hz | -1.30 |
| 958 Hz | +0.53 | | | |
| 916 Hz | +0.49 | | | |
| 2353 Hz | +0.36 | | | |
| 212 Hz | +0.32 | | | |

## The reading

**Inside 150 to 350 Hz the chain does two opposite things.** It raises prominence at 168 to 212 Hz and lowers it at 261 to 316 Hz. The 261 to 316 Hz content is in the DI: that is the playing, and the amplifier already holds it down relative to its neighbours.

So one band across the whole region is the wrong shape. It treats two different problems, and on the upper half it duplicates work the amplifier has already done. The part the rig is responsible for is roughly **165 to 215 Hz**.

The largest additions are not in that region at all. 2.4 to 2.7 kHz and around 700 Hz both move more than anything below 350 Hz.

The chain's low-pass and high-pass are visible as expected: 5.4 to 5.8 kHz and 70 Hz are the most flattened bins after the 261 to 316 Hz group.

## How far this can be trusted

**A single bin's delta is inside the scatter.** Around 1 dB is the same size as the spread a single reading shows for no change in setting, measured in `dsp-core/src/dynamics/resonance/README.md`. What carries the argument is that **contiguous bins move together**: 2353, 2446, 2542, 2642 and 2745 Hz are all positive, and 261, 279, 297 and 316 Hz are all negative. Five adjacent bins agreeing is a band. One bin alone would be nothing.

**The overall mean delta is -0.36 dB across all 117 bins.** Distortion raises the local spectral envelope everywhere, so a peak in the rig stands less proud than the same peak in the DI. That is why the differential and not the absolute rig figure is the right read, and why the rig's own table of worst offenders is misleading on its own.

**The `peak_prominence_db` column in the committed data is dominated by onsets and is not argued from here.** It reads 63.8 dB in the 40 Hz bin, which is the step out of the 7 s of digital silence at the head of the take: during true silence every bin sits at the floor, so the reference across bins is the floor too, and the first broadband transient stands arbitrarily far above it. Prominence is unbounded when there is nothing to be prominent against. The mean over 288 s is not materially affected, being one frame of several hundred.

## Not settled

**Whether the additions are resonances or harmonics.** Distortion generates harmonic content the DI does not have, so "what the chain adds" conflates a cabinet resonance with harmonic generation. The 2.4 to 2.7 kHz cluster is as likely to be distortion products as a cabinet peak, and nothing here separates them. Re-amping the same DI through a load box with no cabinet, against the same DI through the cabinet, would.

**Whether 165 to 215 Hz is the cabinet or the room.** One rig, one take, one capture. A second cabinet, or the same cabinet in another room, would say which.

## What it suggests

A single band across 150 to 350 Hz cannot tell 182 Hz from 297 Hz, and here the two want opposite treatment. That is a reason to prefer a per-bin suppressor over a one-band multiband when the dynamic half is built. It is a reason and not a decision; the decision is not taken and does not belong in this file.

**Followed up by** [the suppressor finds what the DI said it would](2026-12-19-the-suppressor-finds-what-the-di-said-it-would.md), which puts the same take through the acting half and finds it concentrating 86 % of its work in the bells that bracket 168 to 212 Hz, from the rig recording alone.
