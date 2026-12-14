# ADR-0046: Tap spacing is signed, and the negative half is where the loop is the figure

## Status

Accepted. Extends the tap mechanism of ADR-0039 rather than changing it: a tap is still
heard and never recirculated, and ADR-0043's sends are untouched.

## Context

The PCM70's Circular Delays is a figure that comes round: three arrivals across the field,
and every repeat plays the figure again rather than smearing it into a wash. R72 reached it
and measured it, and the way it was reached was unexpected — the loop is the *whole
pattern*, not its first step. The base read sits at the end of the figure and the earlier
arrivals are shorter reads on the same line.

A tap spine that only counts forwards cannot express that. Its taps fill the time *after*
the first repeat, so a pattern is a train that marches away from the loop and each lap
averages into the last. The layout R72 measured needed `Tap` set element by element, which
is exactly the thing the spine exists to avoid: four taps times three numbers is a space
where most points are not patterns.

Three ways to add it were available. A second spine, or a layout enum (`Train`, `Cluster`)
— both of which make a mode out of something that is not one. Per-tap controls, which the
module header already argues against. Or one axis with a sign.

## Decision

`TapSpine`'s spacing is signed. Positive fills the time after the first repeat; negative
fills the time before it, so the base read is the last arrival of the lap rather than the
first, and repeating the lap repeats the figure.

Two details come with the negative half, and both are needed for it to sound like a circle
rather than a reversed train:

* The pans alternate in the order the taps are **heard**, which is reverse index order.
* Tap zero sits in the **centre** backwards, where forwards it faces left. Backwards it is
  the arrival the lap ends on, and a lap that ends in the middle is what makes the next one
  read as the same figure coming round again.

This is one structure and one control, which is the rule the project holds to (ADR-0028,
ADR-0029): the only difference between a train and a circle is which side of the base read
the pickups sit on. A mode would need a structural obstruction, and there is none — the
reads, the loop and the stability criterion are identical either way.

## Consequences

The pattern becomes a setting (`Settings::taps`, `tap_spacing`, `tap_decay_db`,
`tap_spread`) and four parameters, which is what lets a preset ship with one: before this,
nothing in the plugin ever called `set_taps`, so the whole multi-tap mechanism was
unreachable from the instrument. "Circular Delays" is the first preset to use it.

Spacing is bounded at -1, where a tap would read at the input itself; the line clamps
rather than refusing, so how far back is usable depends on the count. Four taps at -1/3
put the last one at the input.

Positions stay multiples of the base time, so the figure follows Range and tempo sync
without knowing they exist (ADR-0039). An 876 ms lap is three beats at 146 BPM.

The preset ships the even cluster rather than the machine's own spacing, whose third
arrival is at 888 ms — 3.041 base times, not 3 (R74). Uneven arrivals would need per-tap
times, which is the spine's whole argument against; the even figure is the sound.
