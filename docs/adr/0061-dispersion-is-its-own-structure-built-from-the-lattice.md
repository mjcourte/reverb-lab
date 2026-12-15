# ADR-0061: Dispersion is its own structure, and the section it is built from is the lattice

**Status** Accepted · **Date** 2026-12-15 · See ADR-0028, ADR-0029, ADR-0056, ADR-0060

## Context

The design stance here is that delay and reverb are one structure and that a second signal
path has to earn itself against a structural obstruction (ADR-0028, ADR-0029). A spring
reverb is the case issue #11 raised as the clearest test of where that stops.

A helical spring carries dispersive waves: group velocity depends on frequency, so an
impulse arrives as a chirp rather than as an impulse. Every delay line in this design has
**constant** group delay — a delay plus a damping filter delays all frequencies equally —
and `--bin groupdelay` has long recorded the network as a flat mean with a large spread,
which is a diffuse field rather than a dispersive one. No coefficient of the network
reaches dispersion, because it is a different operator.

Issue #11 proposed a route that kept it inside the network: make the per-line diffuser
count a runtime value rather than `DIFFUSERS_PER_LINE`, and grade the coefficients. It also
said, correctly, that whether this ends up a corner of the same space or its own engine
sharing a primitive should be **discovered by measurement rather than assumed in either
direction**.

## Decision

Its own structure, in `effects/spring.rs`, built from [`LatticeAllpass`] and touching
nothing in the FDN.

Two findings decided it, and the first was not the one the ticket expected.

**The diffuser is the wrong section.** `SchroederAllpass` sets its phase by a delay length,
so its notches sit evenly at `fs/M` and there are hundreds of them; cascading more of those
builds a denser comb, not a graded delay-against-frequency. Its own doc comment already
said it could not stand in for the lattice form. `LatticeAllpass` — first order, one
coefficient placing one quarter-turn crossing — is the standard dispersive-delay section,
and it is already here because ADR-0056 brought it in for the phaser. So the route through
`DIFFUSERS_PER_LINE` does not reach the target however long the cascade is made, and making
that constant a runtime value would have changed the structure every other front end shares
for nothing.

**Quantity and grading both buy slope, and grading buys more.** Measured as the span from
the 100–500 Hz band's mean group delay to the 8–16 kHz band's: four uniform sections tilt
it 1.26 ms, sixty-four 5.04 ms, a hundred and twenty-eight 10.08 ms, and sixty-four graded
across 300 Hz to 6 kHz 16.39 ms. Four sections is what a reverb line carries, and it barely
tilts at all.

The assembled tank keeps the slope — about two to one across the band at size 1, further at
size 2 — while also showing the large spreads of a diffuse field, because three springs in
feedback build one. A real tank is both; the slope is the part the network cannot do at any
setting.

## The tank is dual mono, and that was a correction

The first build summed the input to one tank and panned its three springs apart, on the
reasoning that a tank has one pickup and so one tank is what to model. That is true of a
tank and wrong for this plugin. A guitar part is mono; summing and then spreading meant it
came back wide, which an amplifier does not do, and the width was the same picture
whatever was played, because it came from the spring placement rather than the signal.

So: two tanks, one per channel, running identical lengths and never meeting. A mono source
gives bit-identical outputs and a mono tail; a stereo source keeps its own image. It costs
twice the springs — 950 ns a stereo frame, about 4.6% of one core at 48 kHz, since the
cascade is the expensive part — and nothing else in the chain doubles.

This is worth a record because the first version was defensible on physical grounds and
still wrong. The question "what does a real tank do" had a clean answer that did not
settle the design, and the one that did was "what does a guitarist plugging into this
expect". Both reasonings are legitimate; the second outranks the first when they disagree.

## Consequences

The FDN is untouched, and a hundred sections per line stay out of Lab, Delay and Reverb.
The lattice is now shared by two structures that use it for opposite purposes: the phaser
sweeps a short cascade for its notches, the spring stands a long one still for its group
delay. That is a primitive doing its job, not a duplicated path.

This is the first time the one-structure stance has been answered with "no" on a measured
obstruction rather than a suspected one, and it is worth saying plainly that the stance
held: the obstruction was real, it was demonstrated before the second path was built, and
the second path shares the primitive rather than forking the engine.

What the ticket called the real design work — the coefficient profile over the cascade
index — is started and not finished. A logarithmic spread is the first thing measured, not
the answer. Clank remains a separate structural toggle, as issue #11 assigns it.
