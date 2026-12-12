# ADR-0017: Freeze bypasses the loop's losses and rounds the read positions

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

Infinite hold needs the energy in the network to neither grow nor decay.

## Decision

Bypass the loop's three losses outright, and while frozen also stop the modulation and
round every read position to an integer.

## Alternatives

**Set the losses to unity instead of bypassing them.** Does not work: the decay gain is an
exponential in each line's own loop length, so no single T60 makes all of them exactly 1.0
at once.

**Leave the read positions fractional.** The subtle one, and the reason this ADR exists. A
fractional read is an interpolation, and an interpolation is a mild low-pass — applied on
every pass. Measured over a minute, a fractional `size` lost **5.82 dB** while an integer
one drifted **+0.06 dB**, because the prime delays make every read exact at integer sizes.
Rounding the reads while frozen costs under a cent of pitch shift, once, and brings the
drift to **-0.01 dB over a minute** at any size.

## Consequences

Freeze is nearly free, as predicted, because the mixing matrix is orthogonal and unity
gains preserve the state's energy exactly (ADR-0001).

The low-pass-per-interpolation fact is general and not about freeze: any interpolating read
in a feedback path darkens what passes through it, every pass.

## Evidence

Tests assert the hold's level over a minute at both integer and fractional sizes.
