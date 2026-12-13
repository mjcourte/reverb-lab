# ADR-0028: Delay and reverb are one structure, separated by density

## Status

Accepted. This is the project's founding premise; the record is here because the
reasoning outlived the design document it was written in.

## Context

The question the project started from: does delay remain a component of reverb, where is
the breakpoint, and is there a region between them?

A reverb **is** a set of delay lines. An FDN is literally N delay lines plus a mixing
matrix, so there is no delay-free reverb and the question is not whether delay is present.
It is what separates the perceptual categories.

The intuitive answer — reverb is a delay with a lot of feedback — is wrong, and precisely
why matters. A single delay line with feedback already has an exponential envelope and a
well-defined T60, so decay time does not distinguish the two. What distinguishes them is
how many reflections arrive per second, and how many resonant modes exist per Hz. Those
are two views of one quantity.

* **Echo density.** Below roughly 30–50 ms of separation the ear fuses successive arrivals
  into one event; above it you hear a discrete echo. For a tail to read as diffuse rather
  than as a pattern of echoes, echo density has to reach the order of a thousand arrivals
  per second. A single line at 250 ms produces four. That is five orders of magnitude, and
  it is the whole gap.
* **Mode density.** Jot's criterion, in `util::min_total_delay_secs`: total delay across
  the network must be at least `0.15 * T60` or the tail sounds like discrete ringing
  modes. The same requirement stated in the frequency domain.

## Decision

Treat the continuum as one parameter of one structure, not a crossfade between two
effects.

An FDN with its mixing matrix set to the identity is exactly N independent delay lines — a
parallel multi-tap delay. The same FDN with a full-rank unitary matrix is a reverb.
Nothing else about the structure changes. So the axis is how much the delay lines are
allowed to talk to each other, and it is continuous because the orthogonal matrices
between identity and full mixing are a connected path.

Four regimes along it, which is why the middle is worth having rather than being a
halfway house:

| Regime | Lines | Delay lengths | Cross-coupling | Diffusion | What you hear |
| --- | --- | --- | --- | --- | --- |
| Comb / coloration | 1–2 | < ~25 ms | none | none | Timbre change, not an echo |
| Discrete delay | 1–2 | > ~50 ms | none or ping-pong | none | Countable repeats |
| Multi-tap, "plex" | 3–8 | ~20–150 ms | weak | light | A cluster, a texture; early reflections |
| Reverb | 8–16+ | spread, coprime | full-rank unitary | heavy | A continuous wash |

The plex region is real and is where early reflections live. It is not a blend of delay
and reverb; it is its own useful place, and the part most reverbs get wrong.

## Consequences

The scatter control is that axis, and the density spine (ADR-0005) is the curve through
the whole space that scatter is one leg of.

**Two parts of the original sketch did not survive contact with measurement, and are
recorded because the conclusion stands while its mechanism does not.**

The sketch proposed building the matrix from butterflies `B(θ)` and cascading `log2(N)`
stages so one angle sweeps the range. What was built instead is `exp(sK)` for a fixed
skew-symmetric generator, orthonormalised — see `mixer`'s own docs for the three
constructions that were tried and rejected with their measured failures, and ADR-0003.
The butterfly argument was right that an angle gives a continuous lossless path and wrong
that 45 degrees is where full mixing sits: the angle that mixes best depends on the line
count, and 90 degrees is a signed permutation rather than a mix (ADR-0026).

The sketch also left open whether the input diffusers should be on the same axis as
scattering or stay independent, reasoning that allpass diffusion smears a transient while
scattering spreads energy between lines, so they are separable. They are implemented
separately — `set_input_diffusion` and `set_scatter` are different controls — and the
density spine then drives both, with staggered knees, because the useful settings are a
curve rather than a plane. Separable in the engine, tied together on the control surface.
