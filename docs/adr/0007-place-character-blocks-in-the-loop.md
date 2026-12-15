# ADR-0007: Place the character blocks inside the feedback loop

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · See ADR-0057

## Context

Every nonlinear and lo-fi stage — drive, bucket-brigade darkening, sample-and-hold,
quantisation — could be placed after the delay or inside its feedback path. The placement
matters more than the block.

## Decision

Inside the loop, with a user switch (`Character In Loop`) to move it out.

## Alternatives

**After the delay.** A saturator there squashes every repeat identically. Inside, repeat
*k* has passed the shaper *k* times, so distortion grows as the echo dies — which is what
a tape machine does, and why a tape echo's last repeats are a dull thud rather than a quiet
copy.

Quantisation is the case that cannot be faked outside at all. An output quantiser adds a
fixed-size error to a shrinking signal, so its noise is constant. In the loop, each pass's
error is written into the delay, read back and re-quantised, so noise accumulates across
repeats while the signal decays and the grain rises to meet the tail.

**Tape hysteresis.** Left out rather than faked. A real treatment needs a magnetic model
with memory; the usual shortcut of frequency-dependent saturation is a waveshaper in
costume, with no measurable claim the drive block does not already make. **Superseded by
ADR-0057**, which keeps the argument about that shortcut and builds the model with memory.

## Consequences

Order within the block is fixed and load-bearing: drive, then sample-and-hold, then
quantise — a real converter chain's order. Decimating first makes the quantiser run at the
reduced rate, which is what makes a low bit depth and a low sample rate sound like one
device rather than two effects. The other order holds an already-quantised signal and
smooths away the grain that was wanted.

A hold creates images at every multiple of `fs/F` that no filter *before* it can remove,
because they do not exist until the hold creates them. That cost a real bug: an audible
whistle in the digital flavour, fixed by adding a reconstruction filter after the hold as
well as anti-aliasing before it.

## Evidence

`grain_in_the_loop_cannot_be_faked_outside_it` for the quantiser argument;
`the_hold_rate_image_is_reconstructed_away` and `dsp-measure --bin lofi` for the images.
