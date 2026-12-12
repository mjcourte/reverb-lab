# ADR-0016: Modulate the mixing matrix for movement without pitch movement

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

A static tail is heard as ringing even when it is spectrally smooth, so it needs movement.
The usual source of movement is modulating the delay lengths, which resamples — and in a
feedback loop every pass resamples again.

## Decision

Offer matrix modulation: sweep the mixer's rotation axis instead of the delay lengths.
Because the matrix is orthogonal at every setting (ADR-0001), rotating the state vector
moves the sound while resampling nothing.

## Alternatives

**Delay modulation alone.** Compounds badly for pitch. Measured on a settled tone, 0.5 ms
of depth produced **59.7 cents** of spread across a three-second tail against the 3.8 cents
a single pass predicts — fifteen times over. The modulation default was cut to 0.15 ms as a
result.

**Diffusion, to smooth the tail instead.** Measurement said diffusion was never the lever:
the late tail is already as diffuse as ideal noise, 29.9 % late-band peakiness against
29.6 % for an ideally diffuse reference. The problem is temporal, which no spectral measure
sees, so it needs movement and not more smearing.

## Consequences

Matrix modulation costs 0.082 cents of pitch spread per per cent of envelope movement
against delay modulation's 2.28 — about 28 times less — and holds energy to +0.08 dB at
full depth across all three topologies. That energy figure is the real losslessness test;
the steady-tone level and the fitted T60 both move for reasons that are not leaks.

It also corrected an overclaim. Delay-modulation compounding had been written off as
"simply wrong" on the strength of a throb measurement. It is wrong for the envelope and
right for pitch, which is a different statement and the one the figures support.

## Evidence

`reverb-measure --bin matrixmod`.

**A crash came out of it.** Centring a symmetric swing of `depth` inside a 0..=1 axis needs
`clamp(depth, 1 - depth)`, whose bounds invert above 0.5 and panicked the audio thread at
full depth. Half the axis is the most a symmetric swing can use, and the control maps its
full travel onto that.
