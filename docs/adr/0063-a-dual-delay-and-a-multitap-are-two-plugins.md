# ADR-0063: Two lines and a tap grid are two plugins, not two halves of one

**Status** Accepted · **Date** 2026-12-15 · **Amends** [ADR-0062](0062-the-delay-is-a-chain-over-the-stereo-delay.md) (which made the Delay a chain carrying both; it now carries the two lines, and the grid is its own plugin)

## Context

[ADR-0062](0062-the-delay-is-a-chain-over-the-stereo-delay.md) rebuilt the Delay as a chain
over `StereoDelay` and gave its taps a grid, on the evidence from issue #25 that the PCM70
`Circular Delays` layout is reachable on one line: the loop is the whole cluster, so the base
read sits at the end of it and the earlier arrivals are negative spacings.

That left one panel holding two independent times *and* a four-tap grid, which is how
`StereoDelay` is in fact built — the taps are extra reads on each line:

```
for ch in 0..2 {
    for tap in taps { ... }
}
```

and `tap_spread` is literally the axis between the two: at 0 a tap is heard where its own
line is, at 1 where its `pan` says. So the structure supports both at once, and the project's
own rule is one structure where one structure will do.

## Decision

Two plugins. **BitShop Dual Delay** owns two times, two offsets, two feedbacks and a
cross-feed pair, with one tap. **BitShop Multitap Delay** owns one time and the full
six-field grid — spacing, level, pan, send, depth and phase a tap.

## Consequences

The structure supports both, but it does not support both *well*, and the obstruction is
specific rather than a matter of taste. A tap's read position is per channel:

```rust
let centre = current[ch] * (1.0 + tap.spacing);
```

while its image is not — at full spread,

```rust
pan_gains(own + (tap.pan - own) * tap_spread)
```

ignores `ch` entirely. So with Time L ≠ Time R every tap is heard **twice, at one point in
the image, at two different times**. That is not a layout anyone would place; it is the
smear a layout turns into when the panel lets both ideas be set at once. Either the grid has
to grow a per-side column it has no room for, or the two times have to be held equal, which
is to say the plugin has to decide which of the two it is. This record makes that decision
once, in the parameter set, rather than leaving it to each patch.

The split was already there in the presets before anyone proposed it: of the delay family's
named starting points, only the single-tap one unlinked the times, and both multi-tap
layouts kept them linked. Nobody had written that rule down.

What each plugin can now do that the shared panel could not:

- The Dual Delay can state an **asymmetric cross-feed**, which needed the core change in
  [ADR-0064](0064-cross-feed-is-a-pair-not-a-scalar.md); and it can link the right feedback
  to the left by the ratio of the times, so two lines at different times decay at one rate.
- The Multitap can give each tap its **own sweep depth and phase**. Four taps a third of a
  turn apart at four depths is a tri-chorus, which one delay line otherwise cannot be, and
  the `Tri-Chorus` preset is that layout. Those two grid rows exist only because the second
  time left.

The identities are new and disjoint: `dev.bitshop.multitap` and `BitShopMultitap0` against
the Delay's unchanged `dev.bitshop.delay` and `BitShopDelay0001`, so a session mixed with the
Delay still loads the Delay. Both are still chains in the sense ADR-0062 defines, both still
resolve through `DelaySetting`, and the Lab still carries every control either of them shows.
