# ADR-0051: An advanced module exposes the feedback matrix, normalised so it cannot diverge

**Status** Proposed · **Date** 2026-12-14 · **Supersedes** ADR-0001 for one module only

ADR-0001 to ADR-0004, which this record argues against, are sections of
[`dsp-core/src/fdn/README.md`](../../crates/dsp-core/src/fdn/README.md) now. The numbers below
name them because this record was written against them and is not yet accepted.

## Context

ADR-0001 refuses to expose the feedback matrix `A` element-wise, and its reasoning is
sound: `A` is applied on every pass, so after *k* passes the signal has been multiplied by
`A^k`. Any eigenvalue above unity diverges and any below adds decay nobody asked for, and
"a single editable cell is enough to do either". The decay calibration leans on the
guarantee directly: it assumes all loss is the explicit per-line gain.

What the record does not weigh is how much of the instrument that closes off. `A` is
generated from two parameters, scatter and rings. For sixteen lines the orthogonal group
has `n(n-1)/2` = 120 dimensions, so the macro reaches a two-dimensional surface in a
120-dimensional space, and that is before any non-orthogonal matrix is considered at all.
The remaining dimensions are not reachable by adding an axis, because the remainder *is*
the point. That is a structural obstruction in ADR-0029's sense rather than a convenience:
there is no continuous control whose sweep covers the space, so the only way to offer it is
a separate surface.

The plugin is a chain of modules — delay, reverb, gate, limiter, modulation — and the
decision here is to add one more that serves the people the macro abstraction is a ceiling
for, without changing what the macro does for everyone else.

## Decision

An **advanced reverb module** exposes `A` element-wise, along with the other structure the
macro owns: per-line delays, diffuser count and scaling, and the interior taps that nothing
can currently play.

ADR-0001 is superseded **for that module and nowhere else**. The ordinary reverb path keeps
its guarantee, and keeps it bit-identically: nothing below changes a single sample of it.

Whatever matrix the user builds is normalised by its largest singular value before use, so
that `‖A‖₂ ≤ 1`. With the per-line decay gains all below unity the loop operator is then a
contraction and the network cannot diverge, whatever has been typed into it. An orthogonal
matrix has largest singular value exactly 1, which is why this costs the macro path
nothing — there, the normalisation is a no-op by construction.

The normalisation is computed when a matrix entry changes, off the audio thread, like every
other structural recalculation (`dsp-core`'s crate header).

The measured singular value and the decay the matrix actually produces are shown, rather
than silently corrected. The module's promise is that it will not explode, not that it will
do what the macro would.

## Alternatives

**Re-orthogonalise what the user enters**, by polar decomposition or Gram-Schmidt. Rejected:
it silently replaces the matrix with a different one, and a control that reports a value it
is not using is the failure ADR-0015 objects to in another setting ("the control lies").
Lossy, asymmetric and non-normal matrices are a legitimate thing to want here; this is the
module for wanting them.

**Allow anything and guard the output.** Rejected on the real-time contract. A non-finite
sample poisons every delay buffer it reaches and stays there until `prepare` rebuilds them,
so the limiter cannot catch it and `panic = "unwind"` is about not taking the host down
rather than about recovering a tank. Divergence has to be prevented rather than survived.

**Expose the orthogonal group's own parameters instead** — 120 Givens angles, or the
skew-symmetric generator that ADR-0003's matrix exponential already works in. Every setting
of those is exactly lossless, interpolates along a geodesic, and keeps freeze and the decay
calibration intact; it is strictly more expressive than scatter and rings and strictly safer
than raw cells. Rejected as the *only* answer, because it cannot express a lossy or
non-normal matrix and those are part of what the module is for. Kept as the recommended
default view of the matrix, with raw cells the deliberate step past it.

## Consequences

**The Decay control stops being accurate.** The calibration assumes all loss is the per-line
gain, which is exactly the "decay nobody asked for" half of ADR-0001's argument. A lossy
matrix shortens the tail and `Decay (T60)` will read high. This is the cost that cannot be
designed away while raw cells are the point, and it is why the module shows the decay it
measures.

**Transient growth is still possible.** `‖A‖₂ ≤ 1` bounds the asymptotic behaviour, not the
transient: a non-normal matrix can amplify for many passes before settling. That is a
feature of the module rather than a defect, bounded by the output limiter, and is written
here so nobody files it as instability.

**Presets.** ADR-0045 makes a preset a `dsp_core::Settings` the measure crate can load and
play. A sixteen-line matrix is 256 floats, so carrying it keeps that property true at the
cost of large presets. *Open: whether advanced state travels in `Settings` or in a side
channel that `--bin presets` can still read.*

**Automation and interpolation.** 256 host parameters is not a reasonable surface, and a raw
matrix does not interpolate between two presets the way two parameters do. ADR-0029 names
exactly this — a mode is "a place the parameter space tears… that cannot be automated
smoothly, interpolated between presets, or swept" — and this record accepts that tear
knowingly, for one module, having found no axis that hides behind it. *Open: which of the
matrix controls are host-automatable at all.*

## Evidence

`every_line_count_and_scatter_is_orthogonal` continues to hold the macro path, and is what
makes the normalisation a no-op there.

ADR-0001's evidence section also says freeze holds energy only because `A` is orthogonal,
and under this record freeze in the advanced module can decay. That is noted so a reader
tracing ADR-0001 finds where it stopped applying, and for no other purpose: freeze fell out
of orthogonality for nothing and lapses the same way. It is not a constraint on this module
and nothing here is shaped to keep it.

Two tests this needs and does not yet have: that normalising an orthogonal matrix returns it
bit-identically, so the ordinary reverb is untouched; and that an adversarial matrix —
entries well above unity, deliberately non-normal — produces a bounded, finite tail at every
line count. The second is the one that has to be written by mutation, since a guard that
never fires and a guard that is absent measure the same.
