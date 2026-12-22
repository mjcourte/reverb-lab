# Claude

# Ring

One carrier on the gain, and the three effects that are positions on it. The shortest signal path in the suite: multiply, then the output level.

## Signal path

```text
 in L ──► (×) ──► × Out Gain ─► out L
           ▲
           └── (1 − Depth) + Depth × c(t)     c: the carrier, Rate, Shape, Skew, Bias, Jitter
 in R ──► (×) ──► × Out Gain ─► out R
           ▲
           └── the same, the carrier read Stereo later
```

Multiply, then the output level. Depth is where the carrier sits against the dry: slow, it is a tremolo; fast with some dry left, AM; all the way, ring modulation, with no dry at all.

## Tremolo, AM and ring modulation are one control

All three are the signal times a carrier, and what separates them is where the carrier sits against the dry signal, which is Depth. Both boundaries fall out of the gain law rather than being chosen, and `dsp-core/src/effects/README.md` is where that arithmetic lives, along with why this is a second block over the same oscillator rather than a wider range on the Tremolo.

What the panel adds is that **the first of the three boundaries is a rate and not a depth**. So the three names are volumes in the `(rate, depth)` plane, the way the network's rooms are volumes in its own space, and the readout under Depth says which one the panel is standing in. It is a readout and not a menu: a menu of the three would be the mode switch ADR-0029 exists to refuse.

**There is no Mix.** A blend against the dry is the gain law again at a lower depth, so a Mix knob would be a second name for Depth and the panel would carry two controls that cannot disagree. Pull Depth back instead; it is the same arithmetic the blend would have done.

## The controls

**Rate** is the carrier, over four and a half decades, skewed hard because the three regions are not the same size on a linear scale. **Sync** takes it from the host instead and reaches one region and not the others: the fastest division a host offers sits near the bottom of hearing, so a synced carrier is a tremolo in time with the track, which is the end that wants to be in time anyway.

**Depth** is the axis above. **Stereo** is how far the right channel's carrier lags the left; at audio rate it reads as width rather than as movement across the field, because what differs between the sides is the phase of the sidebands. At the top of the range the two wet signals are inverted against each other and a mono sum cancels the effect outright. The range reaches that deliberately, a real setting with a real cost rather than a mistake to fence off, and the component's test is where the cost is written down.

**Shape, Skew, Bias and Jitter** are the carrier itself, reaching the same `Lfo` the delay sweeps use, and at audio rate they are timbre rather than sweep shape. A sine carrier puts energy at the sum and the difference and nowhere else: two new partials for every one that went in. Every other point on the axis gives the carrier harmonics of its own, each bringing a sideband pair, so the result is a cluster instead of two notes. Skew leans the cycle, putting energy into the carrier's *even* harmonics and so into a second family of sidebands between the first. Bias is not another Depth: it pins both of the carrier's peaks and changes where it dwells, so what moves is the balance between the sidebands rather than how much of the source survives. Jitter wanders far more slowly than the carrier runs at any setting, so it is not a detune but an oscillator whose amplitude collapses and recovers at random.

## What it folds

Nothing here band-limits the product, and the shape axis is what decides whether that matters.

- A **sine** carrier cannot fold at any setting offered. The highest partial it can make is the carrier's ceiling above the input, and that does not reach Nyquist at 48 kHz.
- Anywhere **else** on the axis the carrier has harmonics, and those reach Nyquist long before its fundamental does. At the square end with the carrier near its ceiling the folded energy is loud enough to hear.

`cargo run --release -p dsp-measure --bin sidebands` has the figures, measured as the difference against an oversampled render of the same settings rather than predicted. It is left in rather than oversampled away for the reasons `dsp-core/src/effects/README.md` gives, and that is the part of the record most likely to be superseded.
