# ADR-0059: A harmonic tremolo is a second phase offset, not a second effect

**Status** Accepted · **Date** 2026-12-15 · See ADR-0028, ADR-0029, ADR-0053

## Context

A harmonic tremolo splits the signal into a low and a high half, modulates each against the
other, and puts them back together. What moves is the balance between the halves rather
than the level, so it is heard as a sweep in tone where a plain tremolo is heard as a pulse
in loudness. It is the Brownface circuit and it does not sound much like the thing it is
named after.

That it needs a band split is what raised the question: band splitting is a second signal
path, and ADR-0028 and ADR-0029 both say a second path is a last resort. The obvious
readings were that it should be a mode switch on the Tremolo front end, or a front end of
its own.

## Decision

Neither. One more control on the existing oscillator: a phase offset between the two bands,
in the same units and of the same kind as the offset between the two channels that was
already there.

```text
out = lp(x) * g(t) + hp(x) * g(t + band)
```

`band = 0` is a plain tremolo, `band = 180°` is a harmonic tremolo, and everything between
is on the axis. `Tremolo::set_band_phase` is the control. The crossover is a second knob
and is inert while the offset is zero.

## Why this is one structure and not two

The split is **complementary**: the low half is a one-pole lowpass and the high half is
`x - lp(x)`, which is a first-order highpass at the same corner and reconstructs the input
exactly. So at a band offset of zero the two halves take the same gain and sum back to the
signal, and the result is the plain tremolo that was there before — not approximately, but
bit for bit, at any crossover. `a_band_offset_of_zero_is_exactly_the_tremolo_it_was` is the
measurement; the component steps the filter over outright at that setting, so the claim is
exact rather than a tolerance.

That is the whole argument. ADR-0029 asks for a structural obstruction before a mode, and
there is none here: no second oscillator, no second amplifier, no second output, and the
zero end of the new control is provably the old behaviour. A mode switch would have been
two code paths to maintain in order to reach a setting one knob already reaches, and a
front end of its own would have duplicated the oscillator, the amplifier and the panel to
change one line of arithmetic.

It also lands the Tremolo panel on a shape it already had. **Stereo** is the offset between
the two sides; **Bands** is the offset between the two halves of the spectrum. Two offsets
on one oscillator, each with a plain tremolo at zero and a different named effect at half a
turn. Density walks a delay to a reverb the same way (ADR-0028).

## What this gives up

The real circuit's two filters are **not** exactly complementary. They are an RC lowpass
and an RC highpass whose phase responses differ, and the error between them contributes to
the swooshiness the circuit is liked for — the bands do not merely trade energy, they also
partly cancel near the crossover.

Exact reconstruction is chosen over that, deliberately, because it is what makes the zero
end provable rather than merely quiet. A pair that nearly reconstructed would make the
plain tremolo a signal that had been through a filter pair and come back almost unchanged,
and "almost" is the thing a mode switch exists to avoid. The phase error is a candidate for
a later control on the split itself; it is not a reason to have two signal paths now.

## Consequences

- One one-pole filter per channel, run only when the offset is non-zero.
- The Tremolo front end carries two more parameters, `bands` and `xover`.
- The panel's scope draws one curve per *distinct* gain. There are four reads — two sides
  by two bands — and the picture shows however many of them differ, which is one when the
  sides are together and there is one band.
- `dsp_core::Tremolo` is no longer only a gain. It owns a filter pair, so `prepare` and
  `reset` have something to do that they did not have before.
- The engine's own tremolo stage gets the control for free and does not yet offer it. That
  is a front-end question, not a core one.
