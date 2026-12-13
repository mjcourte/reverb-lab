# ADR-0029: What is allowed to be a mode

## Status

Accepted. Moved here from the design document, with one retraction preserved.

## Context

ADR-0028 makes the continuum one axis of one structure, and ADR-0005 puts the useful
settings on a curve. Both push in the same direction: prefer a continuous control to a
switch. A mode the user flips is a place the parameter space tears, and every one of them
is a thing that cannot be automated smoothly, interpolated between presets, or swept.

So modes need a reason, and the reason has to be structural rather than convenience.

## Decision

These four are modes, and this is why.

1. **Topology: identity, rotation, permutation.** The single-cycle ring used for
   ping-pong has determinant `(-1)^(N-1)`, so for even N it sits in a different connected
   component of `O(N)` from the identity, and no continuous energy-preserving path reaches
   it. It generalises to N lines as energy walking `1 -> 2 -> ... -> N -> 1`, which
   combined with per-line pan is energy physically travelling across the stereo field.
2. **BBD clock coupling.** `cutoff = f(delay_time)` is a dependency between parameters,
   not a coordinate in parameter space.
3. **Tape hysteresis.** A nonlinearity with memory is a different operator, not a
   coefficient setting. (Not implemented: see `character`'s "What is not here".)
4. **Tempo sync and divisions.** A dotted eighth does not continuously interpolate with a
   triplet quarter. Discrete by nature.

And these are explicitly **not** modes, because they reduce to continuous controls:

* Mono, dual-mono, mono-to-dual and ratio-linked stereo are pan configurations plus an
  input-routing blend. The earlier "stereo modes" list collapses into pan plus input
  width.
* Hall, plate and room are regions in parameter space, not settings (`regions`).
* Delay against reverb is the scatter axis (ADR-0028).

## Consequences

**The first item was originally stated as "true ping-pong is necessarily a mode", and
that was too strong.** The determinant obstruction applies to that particular permutation,
not to ring routings in general. Only the `n = 2` stereo case is genuinely stuck. What
followed from noticing that is the ring *amount* control, which walks continuously from
identity to a full ring, so the thing that had been a mode is now a position on an axis
for every line count but two.

That is the pattern this record is for: a mode justified by a real obstruction can still
turn out to be narrower than the argument that justified it, and the useful move is to
find the axis hiding behind it.
