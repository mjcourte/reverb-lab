# ADR-0058: An amplifier is a device on the character axis, not a second control

**Status** Accepted · **Date** 2026-12-15 · See ADR-0022, ADR-0029

## Context

The question asked was whether a drive-and-recovery character belongs on the reverb tanks:
tube against solid state against clean.

A nonlinearity with a recovery time constant is the same shape of thing as the tape work in
ADR-0057, so the machinery was already going to exist. What had to be decided is where it
hangs off the control surface.

## Decision

Two more variants on the existing `Flavour` axis — `Tube` and `SolidState` — and nothing
else. No second drive control, no second signal path, no mode switch.

`Clean` is not a variant, because every flavour is already clean at amount zero and that is
the one point they share (ADR-0022).

## Why the flavour axis and not a control of its own

An amplifier is a medium in exactly the sense the other three are: a thing the signal passes
through that has blocks the others do not have, and one axis of how hard it is being worked.
It fits the shape ADR-0022 settled on without stretching it. A second Drive control would be
a second thing to automate, a second thing for every preset to carry, and a second place in
the chain to maintain — and ADR-0029 wants a structural obstruction before any of that, not
a convenience.

The two amplifiers differ in two measurable things and in nothing vague.

**Symmetry.** A triode stage is single-ended, so its two halves see different curvature and
the distortion is mostly second order. A push-pull transistor output stage cancels the even
orders and clips both halves alike. Modelled by driving one half harder and scaling it back,
which leaves the small-signal gain at 1 on both halves while they saturate at different
levels. Measured at 220 Hz: the valve's second harmonic runs 30 dB above the transistor's
at every drive, and the transistor leads on the third.

**Recovery.** Drive a triode past grid conduction and the coupling capacitor charges, moving
the operating point away from where the signal sits; it drains through the grid leak over
tens of milliseconds. That is blocking distortion, and it is why a valve stage pushed hard
goes momentarily quiet and loose after a transient instead of simply louder. Measured: 4.9 dB
down on a 20 mV probe immediately after a loud passage, still 1.1 dB down 30 ms later. The
transistor stage has no equivalent accumulation.

The blocks sit inside the feedback path like everything else in Character (ADR-0007), so the
shift accumulates over a tail rather than being applied once.

## What this is not: the drive and recovery stages around a tank

The question's own words were about the gain stages that **bookend** a spring tank in a
guitar amp — a driver into the tank's transducer and a recovery stage amplifying what comes
back off it. That is a different claim from this record's, and this record does not make it.

The difference is placement, not flavour. A bookending pair is two instances of a block in
two positions in series with the reverb, where the driver sees the dry input and the
recovery stage sees the tail — and the recovery stage is the interesting one, because it is
a high-gain stage amplifying a very small signal, so it is where a real amp's hiss and most
of its drive-dependent character come from. Character's blocks are in a feedback loop
instead, and the delay's `Placement` switch is the existing vocabulary for that question
(ADR-0007).

Nothing here forecloses it, and it is not built: the character blocks reach the delay only,
and the reverb path has no instance of them at all. Whether the pair is one block in two
placements or genuinely two blocks is the first thing a record for it has to settle, and it
should settle it with a measurement of what the recovery stage does to a tail that the
driver cannot do to the input.

## Consequences

The plugins' mirror enumeration is no longer the delay's: `DelayFlavour` is now `Device`,
because two of its five members are amplifiers rather than storage media and none of them is
a property of the delay. The host-facing parameter id stays `dflav`, so no saved session
moves; only the Rust name and the displayed name changed.

Renaming it also found a test asserting against `"dflavour"`, an id that has never existed —
so the Reverb panel's check that it does not expose the device selector had been passing
vacuously. It passes on the real id now.
