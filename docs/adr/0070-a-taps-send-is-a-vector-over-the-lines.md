# 0070 — A tap's send is a vector over the lines, normalised in one budget

## Status

Accepted.

## Context

The Mega Delay is the Dual Delay with its taps exposed, and the Dual cross-feeds its two
lines. The obvious parity move is to cross-feed the two engines: take each one's output
into the other's input behind a scalar.

`--bin megacross` measured it. Two engines at 290 and 410 ms, four taps each sending 0.35.
It stays a **delay** — peak echo density 0.29 against the 0.9 that marks the point arrivals
stop being countable — so ADR-0028's worry, that cross-coupled delay lines are the reverb
written again, does not bite at two lines. But every setting at or above 0.5 diverges, at
feedback 0.3 as well, and the highest stable coupling falls from 0.50 to 0.40 as feedback
goes 0.3 to 0.9.

That failure has a name here. The engines already spend loop gain on feedback and on four
tap sends; a scalar added on top is element-wise control of a two-line feedback matrix,
which is exactly what `fdn/mixer.rs` refuses to expose and for exactly this reason
(ADR-0001..0004).

A rotation is the usual answer and does not fit. It has to *replace* each engine's
self-feedback rather than add to it, and that feedback is internal to two separate objects.
Replacing it makes the pair one object holding a 2×2 matrix, which is an FDN.

## Decision

A tap's send is a **vector over the lines**, not a scalar into its own.

[`Tap::cross`] joins [`Tap::send`] and the base read in the *same* normalising sum, so
routing a tap out of its delay takes from what circulates there rather than adding to it.
What crosses joins the other delay's **feedback write**, not its input, so it goes round at
Feedback once rather than twice. The pair is then one two-line matrix whose column sums are
still one, and the round trip is still the Feedback value — the same guarantee ADR-0043
gives a single delay with sending taps, extended to two.

`StereoDelay::process_crossed` carries the two buses. The caller owns the buffers, because
nothing in `dsp-core` knows a maximum block size and `process` must not allocate.

On the panel this is **Send A and Send B** under each tap, named for where they land. Four
taps, two engines, eight knobs.

## Consequences

`--bin taproute` sweeps feedback 0.3 to 1.5, send 0 to 0.8 and cross 0 to 1 at two and four
taps: **stable everywhere**, including above unity, where the delay is already
self-oscillating by its own design and the cross cannot be blamed for it. That is the
guarantee working, and it is why these knobs need no ceiling while `megacross`'s scalar
needed one at 0.4.

It is live rather than inert: against the uncrossed patch the output differs by up to 0.148
and carries 0.83 of the energy.

**Density falls** as the cross rises — 0.033 to 0.016 at four taps. Routing a tap away
simplifies its own engine's loop while the pattern crosses over, so this buys a change of
*where each figure lands*, not more arrivals. The uncoupled scalar raised density and could
not be held stable; this holds and does the other thing. Anyone reaching for these knobs to
thicken a tail is reaching for the wrong control.

The buses are a block old. A sample-accurate exchange needs the two engines to be one
object, and that object is the network this project already has.

## What this is not yet

The general case is tap `j` of line `i` feeding every line, which is the network's input
matrix. At two lines the vector is one extra knob per tap and the budget argument holds it
safe. At `n` it is a genuine element-wise matrix, which is the thing ADR-0001..0004 will
not expose. The generalisation belongs with the reverb work, not here.
