# ADR-0042: The decay gain calibrates the mean of a loop's decay rates, not the one you measure

## Status

Accepted. The null result for R51, and the record of why no compensation was added.

## Context

A line's per-pass gain is solved from its own loop length: `g = 10^(-3L/(T60 fs))`, with
`L` the delay plus the diffuser delays, so that a line asked for 2 s decays in 2 s. R32
measured that it does not. At full scatter a 2 s request read 2.07 s at 500 Hz; at the
identity it read 2.41 s, around 20 % long, in every octave band, with r-squared between
0.993 and 0.999. Neither of the two standard explanations applied: the fall was not
broadband-only, so it was not the bend ADR-0023 warns about, and the fit was straight, so
it was not a sparse tail defeating the least-squares.

R32 read this as the *matrix* mattering — the title it inherited was "decay runs long when
the network is not mixed" — because scatter was the axis it had been sweeping. R51 asked
for the mechanism before deciding whether to compensate, on the grounds that "Decay not
delivering the requested time" is a user-visible fault.

The mechanism is not the matrix, and the arithmetic is not wrong.

## Decision

**Calibrate the mean, state that it is the mean, and add no compensation.**

A line is a delay of `L` samples, a chain of Schroeder allpasses of delays `m_i` all at
coefficient `g`, and the gain `gf`. Its poles are the zeros of

```text
    P(z) = z^L * prod_i (z^m_i - g)  -  gf * prod_i (1 - g z^m_i)
```

which is monic of degree `L + sum(m_i)` with `P(0) = -gf`. The product of the root
magnitudes is therefore `gf` *exactly*, whatever `g` is and however many allpasses there
are, so the geometric mean pole radius is `gf^(1/loop)` — which is what `feedback_gain`
solves for. The loop-length correction is exact, and exact on the mean alone.

What the coefficient changes is the *spread*. Root-found on a scale model of the shipped
geometry, for a 2 s request:

```text
 diffusion    gmean r      T60 mean   T60 fast   T60 slow
 0.00       0.9999280        2.000      2.000      2.000
 0.20       0.9999280        2.000      1.769      2.386
 0.40       0.9999280        2.000      1.586      3.030
 0.60       0.9999280        2.000      1.440      4.317
 0.65       0.9999280        2.000      1.408      4.869
 0.80       0.9999280        2.000      1.323      8.179
```

The mean does not move at the seventh decimal while the slowest mode goes from 2.0 s to
8.2 s. A Schroeder fit follows the slow end of that spread, so a correctly calibrated line
measures long — **at one line, with no matrix at all**, which is the observation that
settles the attribution. The matrix's actual role is the opposite of the one R32 gave it:
coupling the lines lets energy leave a line where a mode is slow for one where it is fast,
which narrows the spread, so opening scatter makes the measurement *better* and looks from
the outside like scatter setting the decay.

The spread is scale-invariant — the same figures to about a per cent at twice and four
times the delay lengths — so it is set by the coefficient and the chain's fractions, and
no choice of `size` or delay length escapes it.

## Alternatives

**Scale the per-pass gain down until the fit reads right.** Rejected, and
`the_decay_gain_carries_no_diffusion_compensation` now fails if anyone tries it. It trades
a mean that is right for a fit that is right: the loop's modes span 1.41 s to 4.87 s about
a 2.0 s mean at the shipped maximum coefficient, and pulling the mean down to centre the
*late* decay on the request makes the *early* decay too fast. There is no single factor
that makes both right, because the thing being compensated is a spread and the
compensation is a scalar.

**Calibrate on a T30 fit instead.** Rejected for the same reason in a slower form: it
makes "Decay" mean "what a -5 to -35 dB least-squares will report", which is a property of
the measurement window and not of the reverb. Table 3 of `decayspread` is the refutation —
at coefficient 0.65 the same band fits 2.14, 2.38, 2.67, 2.91 and 3.07 s over five
successive 10 dB windows, so there is no window-independent number to calibrate against.

**Cap the coefficient lower.** Unnecessary, and it would cost the density the allpasses
are there to buy. The spine already keeps it at or under 0.65 and, more to the point,
never pairs it with a low scatter.

## Consequences

**The user-visible half of R51 does not exist.** Measured along the shipped density spine,
every octave band lands within +6.4 % and -3.5 % of the request at every density, with no
trend in density. R32's 20 % came from holding diffusion at the spine's maximum while
sweeping scatter to zero, and the spine cannot produce that pair: scatter finishes its
ramp at density 0.70 while diffusion does not reach its maximum until 1.0, so by the time
the coefficient is deep the matrix is already fully open.
`scatter_leads_diffusion_all_the_way_along` has asserted that ordering since ADR-0005, for
reasons that had nothing to do with decay, and it turns out to be what keeps this safe.
That is worth knowing: the guard is load-bearing for a second reason now, so weakening it
would reopen a fault in a different control.

**"T60" is a mean, and the tail is longer than it.** This is a property of allpass
diffusion, not of this implementation, and it is arguably the right behaviour — a room's
modes do not share a decay rate either. But the figure in the manual is the mean, and
anyone comparing this against a reverb whose tail is not diffused will hear ours as the
longer one at the same setting.

**A claim in two places was wrong and is now corrected.** `DensitySpine::apply_to` said
that nothing the spine touches can "change its decay time", and the README said sweeping
the matrix "cannot change the decay". Both are true of the mean rate and false of the
measured time, which is exactly the distinction this record exists to draw.

## Evidence

`cargo run --release -p reverb-measure --bin decayspread` — five tables: the isolated line
(the cause), the scatter-by-diffusion grid (the exoneration), the fit-window sweep (no
single rate), the spine (no user-visible fault), and the pole radii with the
scale-invariance check (the mechanism).

`the_decay_gain_carries_no_diffusion_compensation` in `fdn.rs` freezes the decision.
