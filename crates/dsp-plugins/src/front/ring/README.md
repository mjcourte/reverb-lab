# Claude

# Ring

One carrier on the gain, and the three effects that are positions on it. The shortest
signal path in the suite: multiply, then the output level.

## Tremolo, AM and ring modulation are one control

All three are the signal times a carrier. What separates them is where the carrier sits
against the dry signal, and that is Depth:

```text
    g = (1 - depth) + depth * c,        c in -1 ..= 1
```

Two things fall out of that expression rather than being chosen, and the whole panel rests
on them:

- **The gain's mean over a cycle is `1 - depth`**, and the mean is the share of the input
  that survives. At full depth there is none of it left and only the sum and difference
  remain, which is what ring modulation means. Below full the source is still there with
  sidebands around it, which is what amplitude modulation means.
- **The gain's minimum is `1 - 2 depth`**, which changes sign at half. Below half the
  carrier never inverts the signal and the gain is an envelope however fast it runs; above
  half the signal turns over for part of every cycle.

The first of the three boundaries is a *rate* and not a depth. An envelope moving below the
bottom of hearing is heard as the level changing; the same envelope above it is heard as
new partials, because the two sidebands have moved far enough from the source to be notes.
So the three names are volumes in the `(rate, depth)` plane, the way the network's rooms are
volumes in its own space, and the readout under Depth says which one the panel is standing
in. It is a readout and not a menu: a menu of the three would be the mode switch ADR-0029
exists to refuse.

`dsp-core/src/effects/README.md` is the record, including why this is a second block over
the same oscillator rather
than a wider range on the Tremolo — the short form being that a carrier whose cycle is
shorter than a buffer has to be read once a sample, and that `Tremolo::set_depth` promises a
gain that never goes negative to projects that are already saved.

## There is no Mix, and there is no room for one

Blending the dry against the wet at `m` gives `(1 - m depth) + m depth * c`, which is the
gain law again at depth `m * depth`. A Mix knob here would be a second name for Depth, and
the panel would have two controls that cannot disagree. Pull Depth back instead: that is
what it is for, and it is the same arithmetic the blend would have done.

## The controls

**Rate** is the carrier, over four and a half decades, skewed hard because the three regions
are not the same size on a linear scale. **Sync** takes it from the host instead, and
reaches one region and not the others: the fastest division a host offers sits near the
bottom of hearing, so a synced carrier is a tremolo in time with the track. That is the end
that wants to be in time anyway.

**Depth** is the axis above. **Stereo** is how far the right channel's carrier lags the
left; at audio rate it reads as width rather than as movement across the field, because what
differs between the sides is the phase of the sidebands. At the top of the range the two
carriers are in opposition and the two wet signals are inverted against each other, so a
mono sum cancels the effect outright. The range reaches that deliberately — it is a real
setting with a real cost rather than a mistake to fence off — and the component's test is
where the cost is written down.

**Shape, Skew, Bias and Jitter** are the carrier itself, reaching the same `Lfo` the delay
sweeps use. At audio rate they are timbre rather than sweep shape. A sine carrier puts
energy at the sum and the difference and nowhere else: two new partials for every one that
went in. Everything to either side of it gives the carrier harmonics of its own, and each of
those brings a sideband pair, so the result is a cluster instead of two notes. Skew leans the
cycle, which puts energy into the carrier's *even* harmonics and so into a second family of
sidebands between the first. Bias is not another Depth — it pins both of the carrier's peaks
and changes where it dwells, so what moves is the balance between the sidebands rather than
how much of the source survives. Jitter wanders far more slowly than the carrier runs at any
setting, so it is not a detune: it is an oscillator whose amplitude collapses and recovers at
random.

## What it folds

Multiplying puts energy at the sum of every pair of partials, and a sum above Nyquist comes
back as something unrelated to either. Nothing here band-limits the product. The shape axis
is what decides whether that matters:

- A **sine** carrier cannot fold at any setting offered. The highest partial it can make is
  the carrier's ceiling above the input, and that does not reach Nyquist at 48 kHz.
- Anywhere **else** on the axis the carrier has harmonics, and those reach Nyquist long
  before its fundamental does. At the square end with the carrier near its ceiling the folded
  energy is loud enough to hear.

`cargo run --release -p dsp-measure --bin sidebands` has the figures, measured as the
difference against an oversampled render of the same settings rather than predicted. It is
left in rather than oversampled away for the reasons `dsp-core/src/effects/README.md`
gives, and that is the part of
the record most likely to be superseded.
