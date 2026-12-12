# ADR-0023: Quote decay per octave band, never broadband

**Status** Accepted · **Date** 2026-12-12 · Was backlog D6, then R31

## Context

The measurement tool reported a broadband T60 at the head of its decay table, then the
same figure per octave band. The broadband number was the one that got quoted, being
first and being a single figure — and it moves with the sample rate for a request that has
not changed.

## Decision

The per-band table is the quotable figure. Broadband follows it, carries the reason it
cannot be compared, and is subject to the straightness check that it previously escaped.

## Why broadband is not a decay time

A reverb tail with damping is a **sum of bands that decay at different rates**, so its
energy decay curve bends. Fitting one exponential to it produces a number that depends on
where the fit window lands on that bend, and that depends in turn on how much spectrum
there is to integrate — which is a function of the sample rate.

The curvature is directly visible in the fit quality. At 192 kHz the broadband fit scores
r² 0.9796 while every band is 0.995 or better, so the broadband row is the one place the
"not a straight line" warning was most needed and the one row it was not applied to.

## Evidence

A 2.0 s request, 6 kHz damping, measured at four rates. Broadband swings 14.5 %; every
band holds within a few per cent of itself across a 4.35x range of sample rate.

```
            44.1 kHz   48 kHz   96 kHz   192 kHz
  broadband    1.740    1.726    1.618     1.488     <- the statistic, not the reverb
    125 Hz     2.031    1.983    1.975     1.996
    250 Hz     2.000    2.051    2.064     2.059
    500 Hz     2.024    2.051    2.008     2.019
   1000 Hz     1.953    1.956    1.945     1.888
   2000 Hz     1.766    1.745    1.747     1.745
   4000 Hz     1.339    1.363    1.375     1.403
   8000 Hz     0.882    0.914    0.913     0.917
```

**The drift is not a fixed fraction, which is why no single figure is printed with the
caveat.** Comparing 44.1 kHz with 192 kHz it is 20.4 % at a 1 s request, 14.5 % at 2 s and
10.1 % at 3 s. A number quoted under every request would be wrong under most of them —
the same trap ADR-0011 found five times over.

## Consequences

Broadband stays computed and stays printed, because it is still valid for comparing two
settings **at one sample rate**, which is what the `matrixmod` and `topology` bins use it
for. `matrixmod` had already reached this conclusion independently and measures energy
instead for its losslessness test.

What changes is that it cannot be read as "the" decay time. The caveat is printed by the
tool rather than left to documentation, because someone reading tool output is not reading
an ADR, and `decay` itself carries the same warning, because that is where the next person
reaching for a single number will arrive.

This is not a bug in the reverb. The per-band table says the decay is right: 125 to 500 Hz
land within a few per cent of the request at every rate, and the gradient above that is
the damping doing its job.
