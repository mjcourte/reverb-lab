# Architecture decision records

One file per decision, numbered, written once and then amended only by a later record
that supersedes it. The point is that **a decision's reasoning outlives the code that
embodies it**: when a module is rewritten, the rejected alternatives and the measurements
that ruled them out are exactly what the next person needs and exactly what a diff
destroys.

This archive exists because `reverb-core`'s design rules cap what a comment may carry —
what the code cannot say, and no more. That rule only works if the trimmed reasoning has
somewhere to go. It goes here, and the comment points at the number.

## Format

```
# ADR-NNNN: <decision, as a statement>

Status, Date, Supersedes / Superseded by
## Context      — what forced a choice
## Decision     — what was chosen
## Alternatives — what was rejected, and the evidence
## Consequences — what this costs, including what it rules out
## Evidence     — the bin, test or measurement that holds it up
```

Measured figures belong in `reverb-measure` and the README, which regenerate them. An ADR
quotes a figure only where the code that produced it is gone, and says so.

## Index

| # | Decision | Status |
|---|---|---|
| [0001](0001-three-matrices-not-one.md) | Three matrices, not one | Accepted |
| [0002](0002-dense-feedback-matrix.md) | A dense feedback matrix built from two parameters | Accepted |
| [0003](0003-geodesic-scatter.md) | Scatter interpolates geodesically, via a matrix exponential | Accepted |
| [0004](0004-rings-are-a-position.md) | Rings are a position on a continuum, not a mode | Accepted |
| [0005](0005-density-spine-staged.md) | One density spine, with staged knees | Accepted |
| [0006](0006-tone-stays-in-the-safe-band.md) | Tone stays out of the throb-prone damping band | Accepted |
| [0007](0007-character-inside-the-loop.md) | Character blocks sit inside the feedback loop | Accepted |
| [0008](0008-micropitch-not-pitch-shifting.md) | Micropitch, not pitch shifting | Accepted |
| [0009](0009-const-generics-not-a-matrix-library.md) | Const generics in the mixer, not a matrix library | Accepted |
| [0010](0010-defer-simd-across-lines.md) | Defer SIMD across lines | Deferred |
| [0011](0011-comments-carry-what-code-cannot.md) | Comments carry only what the code cannot | Accepted |
