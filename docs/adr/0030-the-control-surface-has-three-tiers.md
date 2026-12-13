# ADR-0030: The control surface has three tiers, and promotion is a trim

**Status** Accepted · **Date** recorded 2026-12-12 · Moved from the retired design document

## Context

"Public" means two different things, and conflating them is how a design ends up with four
hundred knobs. One axis is Rust visibility; the other is whether a human is meant to touch
it. Most of the interesting controls here are `pub` in `reverb-core` while being firmly
internal to the instrument, and ADR-0005's density macro only works if that distinction is
structural rather than a convention someone has to remember.

## Decision

Three tiers, by who writes a value rather than by who can see it.

| Tier | Who writes it | Where it lives |
| --- | --- | --- |
| 1. Public | the user, via host automation | plugin parameters |
| 2. Internal | the macros | `pub` in `reverb-core`, absent from the plugin |
| 3. Derived | computed from the other two | private fields, no setter at all |

Tier 2 is the set the density macro drives — line count, scatter, per-line diffusion,
input diffusion, pan spread, modulation depth — and `DensitySpine::apply_to` is the
complete list, with no other path by which a macro reaches the network.

**Tier 2's complement is the mechanism behind the decay-independence rule**, not a
coincidence: decay, damping, size, topology and per-line pan are structural setters no
macro touches, which is why `Region::apply_to` can move you to Plate without disturbing a
decay you already chose.

Tier 3 has no setter in any API because setting it directly would let the network fall out
of calibration: the per-line primes, the diffuser delays derived from them, `loop_length`,
the per-line `gain`, the pan gains, and the matrix entries. `loop_length` and `gain` are
the pair that matter — decay calibration is a derived consequence of the loop *including*
its allpasses, and both of the bugs this project has hit there (a zero-gain allpass still
charging its delay; `prepare` discarding input diffusion) were derived state getting out of
step with its inputs. Keeping them unreachable is what makes the single `recompute_gains`
path trustworthy.

## Alternatives

**Expose the per-line elements.** For 16 lines that is the matrix at 256, pan at 16, time
at 16, character at 48 and modulation at 64: about 400 values. VST3 can carry them and no
host UI can present them, and more to the point nobody tunes 400 values by ear. The rule
that replaces it is **expose the generators, not the elements** — `O(1)` controls that
*produce* the per-line values, with per-line override as an escape hatch rather than as the
interface. Pan comes from a spread and a pattern, time from size and skew over the prime
table, the matrix from scatter and topology (ADR-0001).

**Promote tier 2 as absolute values** when an editor arrives. Rejected in advance: an
absolute value means the macro either stops working or silently fights the control. When
the six become visible they should be **bipolar trims added to what the macro computes**,
which keeps the macro primary and still makes "Plate, but less diffuse" expressible.

## Consequences

One hazard, stated plainly: `set_line_pan` is a tier-2 setter in name but not in effect,
because `set_pan_spread` regenerates every line's pan, so a per-line override is silently
lost if a macro runs afterwards. The ordering rule is *macro first, overrides second*, it is
documented on `set_pan_spread` itself, and it is the single place where two tiers collide.
If per-line pan ever becomes a plugin parameter it needs a real override flag rather than a
documented ordering — which is the same argument the trim rule above makes, five more
times.

Two things sit on no tier at all. The **region readout** is a computed string, not a value;
making it a parameter would imply it is automatable and editable, which it is not, so it
belongs to an editor. The **reverb modulation rate** is a hardcoded 0.7 Hz inside
`DensitySpine::apply_to`: not user-facing, not macro-driven, not derived from anything. It
is flagged here rather than left silent, and it should either earn a justification in the
spine's own documentation or become a real control.

Per-line pan and per-line time stay in tier 2 regardless of what the editor grows into.
Sixteen of anything needs a canvas, not a parameter list.

## Evidence

`DensitySpine::apply_to` is the tier-2 list; the five it never touches are what
`Region::apply_to` relies on, and there are tests that applying any region leaves a
previously set decay intact and that every region is reachable at any decay. The density
sweep in the engineering log is the measured version: T60 holds within 1.68–1.79 s of a
2.0 s request across the whole macro travel.
