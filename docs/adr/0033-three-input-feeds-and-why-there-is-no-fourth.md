# ADR-0033: Three feeds decide the routing, and the fourth one is refused

**Status** Accepted · **Date** 2026-12-13 · R21

## Context

The plugin has two halves, a stereo delay and an FDN, and until now only one control
connected them: Delay → Reverb, the send. The other two connections existed but were not
controls. The delay was given the gated input at an implicit gain of 1.0, and so was the
reverb's pre-delay — the sum was written `fed + delay_out * send`.

That implicit 1.0 on the reverb's input is the interesting one, because it meant the
network heard the dry signal **whatever the send was set to**. Turning the send up added
the repeats on top rather than replacing the dry feed, so the two halves could not be put
in a line at any setting. The plugin could do parallel and it could do parallel-plus, and
it was described as though it could do series.

## Decision

Expose the two implicit gains as parameters, Input → Delay and Input → Reverb, smoothed at
`GAIN_SMOOTH_MS` like the levels and the send. Three feeds then decide the topology:

| feed | before | now |
| --- | --- | --- |
| Input → Delay | implicit 1.0 | a level |
| Input → Reverb | implicit 1.0 | a level |
| Delay → Reverb | the send | unchanged |

Series, parallel and the blend between them become positions on continuous controls. This
is the test ADR-0029 sets for anything that wants to be a mode: a mode needs a structural
obstruction, and there was none here — only two numbers nobody had exposed. No second
signal path appears and nothing is duplicated, because the controls sit exactly where the
code already summed.

**The feeds take the gated signal, not the dry one**, so a gate set Into Effects still
applies to both halves.

**They are inputs, and the levels remain outputs.** A feed decides what a half is given; a
level decides what it returns. On a tail that is already ringing these are audibly
different gestures, which is why they are not collapsed into one control per half.

## There is no Reverb → Delay feed, and that is a refusal rather than an omission

A fourth feed would close a loop around both machines. Nothing in this project calibrates
the gain of a loop that large.

The delay's own feedback is capped by `SAFE_FEEDBACK` for exactly this reason, and R60 is
the ticket for relaxing even that behind a guard. The FDN's decay is calibrated from its
loop length *including* its allpasses, and ADR-0030 keeps that derived state unreachable
so it cannot fall out of step. A path from the FDN's output back into the delay's input
would sit outside both of those calibrations and inside both loops: the stable region
would depend on the delay's feedback, the FDN's decay, the send, and the new feed, with no
single place that bounds the product.

So the fourth feed is not refused because it would sound bad. It is refused because it
needs its own stability story before it needs a knob, and nobody has written one.

## Consequences

Five controls and two monitoring switches now decide what reaches the ear: two feeds, one
send, two levels, and the mutes and solos from R58. That is more than three, and R40's
priority cluster grows to match.

Two controls become inert in a new way: with Input → Delay at zero the whole early column
does nothing, and Delay → Reverb does nothing with it. R57 is the ticket for showing that.

Presets write the feeds, unlike the mutes and solos. A preset chosen while the halves are
in series would otherwise not be the preset. Every preset written before this decision
inherits unity from `Preset::default`, so none of them changed.

This cannot be validated by measurement. `reverb-measure` depends on `reverb-core` only
and cannot capture the assembled plugin chain — the gap R53 tracks — so the routing is
pinned instead by extracting the two sums as free functions, `delay_input` and
`reverb_input`, and stating the positions as a table in
`the_feeds_place_the_halves_in_series_or_parallel`. Extraction is what makes the claim
testable at all; it buys nothing else, and the functions are called from one place each.
