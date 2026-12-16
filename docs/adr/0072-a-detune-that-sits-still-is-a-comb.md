# 0072 — A detune that sits still is a comb, so it drifts, and the pair drifts in opposition

## Status

Accepted.

## Context

A micropitch voice against a dry signal is two copies a fixed interval apart. The interval
is small by design — a few cents — so over any short window the two are nearly in tune and
what the ear gets is a comb whose notches crawl. Fixed, that comb is a timbre: the ear finds
it and holds on to it, and the effect stops reading as a second player and starts reading as
a filter. It is the oldest complaint about cheap doublers and it is structural, not a
tuning error.

Real doubling does not sit still. Two takes of the same part wander against each other by a
cent or two over seconds, and that wander is most of why two takes sound like two players.

## Decision

The detune drifts. `Micropitch::set_detune_mod` gives the pair a depth in cents and a rate
in hertz, and the drift is folded into `step` — the amount the read pointer walks by, which
*is* the pitch — rather than applied beside it, so turning the depth off puts the component
back exactly where `set_side_cents` left it.

Two things about how it is applied are the decision rather than the implementation:

**Each side drifts in its own direction.** The wobble is signed by the sign of that side's
own cents, so a pair set to +8 and -8 with a depth of 1 travels +7..+9 and -7..-9. The pair
widens and narrows; it does not slide. A side set to no detune has no direction to lean and
is left alone, because a side whose whole setting is "not detuned" must not acquire one from
a depth knob.

**The two sides drift in opposition**, half a cycle apart. Two voices at the same point of
the same wobble are one voice twice as loud, which is the thing a doubler exists not to be.

It runs at control rate, one update per `MOD_STRIDE` samples. The detune is two `powf` to
recompute and the drift is a fraction of a hertz; per sample would be paying audio rate for
a control-rate quantity.

The panel draws it, from `Lfo` and the same sign handling the audio uses — a picture drawn
from its own idea of the waveform is a second implementation, and the first time the two
disagree the picture is the one that convinces. Signed cents, so a pair leaning opposite
ways is two curves either side of zero.

## Consequences

Depth and Rate are a preset's business and are written by one; Shape, Skew and Jitter are
the player's hand on the waveform and are not. A detune that sits still and one that breathes
are different sounds, which is the test for whether a preset should have an opinion.

`EVH` carries a cent at 0.18 Hz. That preset is the case this was built for: it is the one
patch here whose whole claim is "two players", and it was also the one shipping as two
echoes (ADR-0071's sibling correction, same commit series).

The drift is bounded at half the detune range so a wobble cannot swing a side through zero.
A side that crossed over would change which way it leans mid-cycle, and the crossfade would
hear that as a jump rather than as a bend.
