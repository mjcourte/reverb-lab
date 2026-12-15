# ADR-0061: Dispersion is its own structure, and the section it is built from is a stretched allpass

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
said it could not stand in for the lattice form. So the route through
`DIFFUSERS_PER_LINE` does not reach the target however long the cascade is made, and making
that constant a runtime value would have changed the structure every other front end shares
for nothing.

**The lattice is also the wrong section, which cost a build.** A cascade of plain
first-order sections, graded across the band, does disperse — and it makes the *wrong
chirp*. A spring has two chirp series. The main one exists only below a transition
frequency fC and has its maximum group delay **at** fC, so lows arrive first and it
ascends; the second is wideband with maximum group delay at DC, so it descends, and it
sits at least 30 dB down. A plain first-order allpass is monotonic across the band, so a
cascade of them can only make the second one. An interior maximum is not a shape it has
at any length or coefficient.

That build shipped and play-testing caught it: smeared, not springy, because the
characteristic chirp was absent. No measurement here caught it, because every figure
taken was a slope — and a slope is exactly what the wrong chirp also has.

The section that works is a **stretched** allpass, `(a + z^-k)/(1 + a z^-k)`. The k-sample
delay folds the first-order curve into k lobes, placing a group-delay maximum at an
interior frequency; `k = fs / 2fC` puts it at the transition. Measured one pass: arrival
climbs 3.2 ms at 300 Hz to 28.4 ms at 4.2 kHz and drops to 3.8 ms at 8 kHz, with chirp
length growing 4.9 ms at 25 sections to 25.2 ms at 100.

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
`LatticeAllpass`, which ADR-0056 brought in for the phaser, turned out not to be the
section after all; `StretchedAllpass` joins it in `primitives/allpass`, and a stretch of
one is bit-identical to the plain section, which a test asserts. One primitive family,
two structures.

This is the first time the one-structure stance has been answered with "no" on a measured
obstruction rather than a suspected one, and the stance held: the obstruction was real, it
was demonstrated before the second path was built, and the second path shares the
primitive rather than forking the engine.

The harder lesson is about measurement. The project's rule is measure, don't assert — and
every figure taken for the first build was real. The build was still wrong, because the
figure chosen was a *slope*, and both chirp series have a slope. A measurement can only
falsify the hypothesis it encodes, and "does it disperse" was the wrong question; "which
way, and where does the group delay peak" was the right one. The test that now guards it
asks for an interior maximum, which no amount of the old structure can fake.

That error survived a full clean bar and shipped. Play-testing caught it. That is worth
recording next to R23 and ADR-0027: the measurement agreed with the design and both were
wrong together, which is the failure mode a measurement culture is least able to see.

What issue #11 called the real design work — the coefficient profile over the cascade
index — turns out not to be a profile at all. Every section shares one stretch and one
coefficient; the shape comes from the stretch, and grading was an answer to the wrong
question. Clank remains a separate structural toggle, as the issue assigns it.
