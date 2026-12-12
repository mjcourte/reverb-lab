# ADR-0019: One ratio knob for gate and expander, in either of two positions

**Status** Accepted · **Date** 2026-12-12 · Was backlog R18

## Context

A gated-reverb sound needs a gate across the wet output. A dynamic feed — quiet playing
never reaching the effects — needs one ahead of them. Hardware splits gate and expander
with a mode switch.

## Decision

One block with a `ratio` parameter and a position selector: off, into the effects, or
across the wet output.

## Alternatives

**A mode switch between gate and expander.** Unnecessary: the ratio subsumes it. 1:1 is
bypass and by 8:1 the curve is already sitting on the range floor, so one knob covers both
and the switch would only name regions of it.

**Exposing hysteresis and stereo linking.** Left fixed at 3 dB and always linked, because
the alternatives have no use: unlinked detection makes the image lurch, and no hysteresis
chatters.

**Attenuating to silence at the range floor.** Rejected — 40 dB down already reads as a
gate, and cutting to silence reads as a fault.

## Consequences

Keyed from the dry signal in both positions, so in the wet position the tail is chopped
rather than merely shortened, and the dry path the listener hears is untouched via a
separate `fed_*` copy.

Two findings a data sheet would contradict, both now recorded by the `gate` bin: a time
knob here is a **one-pole time constant**, so the familiar 10-90 % figure is 2.2x larger
(measured 2.20-2.29x across three orders of magnitude); and hold overshoots by a constant
19.5 ms, which is the detector's own fall rather than a scaling error.

## A panic path came out of it

`send_r`, `din_l` and `din_r` were sized once at construction and never added to the resize
list, while the guard in `process` measured only `dry_l`. A host negotiating a block over
16384 passed the guard and indexed off the end — a panic on the audio thread, which this
crate's rules forbid.

Fixed both ways: every buffer is on the list, and the guard now takes the **shortest**
buffer, so a future omission refuses the block instead of crashing. The sizing was
extracted into its own function so a test could reach it at all, since `activate` needs a
host context.

The general lesson is the second fix, not the first. A guard that measures one member of a
set it assumes are equal is a guard that will eventually be wrong about the set.
