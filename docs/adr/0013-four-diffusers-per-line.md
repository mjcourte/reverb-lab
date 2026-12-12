# ADR-0013: Four allpasses per delay line, not two

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · Was backlog R16

## Context

Each line carried two Schroeder allpasses on no stated reasoning. The literature suggests
four to eight for the input chain, so the question was whether the per-line chain gained
anything from more.

## Decision

Four, as `DIFFUSERS_PER_LINE`, a compile-time constant.

## Alternatives

**Two, the status quo.** Measurably worse, and the clearest figure is a failure rather
than a ratio: at density 0.5 on eight lines, one and two diffusers **never reach the
mixing threshold at all**.

**Make the count a runtime knob.** Rejected. Sweeping it means rebuilding, which is
deliberate: a runtime control is a design decision the measurement did not ask for, and it
would multiply the state every line carries for a parameter nobody sets twice.

## Consequences

Costs 242 to 341 ns a sample, which is 1.21 % of a core becoming 1.64 %.

It also moved T60, which is a real cost and was not hidden: measured decay drifted from
1.68-1.79 s to 1.64-1.74 s against a 2.0 s request. Allpasses sit in the feedback loop, so
adding them lengthens the loop the decay gain is calibrated against — a pre-existing bias
slightly worsened. The clean end is unaffected: density 0.0 to 0.2 still never mixes, which
is what it is for.

Two figures in this project's comments went stale because of this change, both caught later
by ADR-0011's sweep: the FDN diagram still said two diffusers, and the density sweep's
quoted T60 range still carried the pre-R16 numbers.

## Evidence

`reverb-measure --bin diffusers`.

```
  count   mixing time, 16 lines, full density   density at 50 ms
      1                                155 ms              0.637
      2                                150 ms              0.765
      3                                 95 ms              0.919
      4                                 55 ms              0.962
```

**The methodology matters more than the numbers.** Mixing time is a threshold crossing, so
it jumps about and 155 against 150 is noise. Echo density at a fixed time is monotonic.
The decision rests on the density column; the mixing-time column is shown because omitting
it would hide that it disagrees.
