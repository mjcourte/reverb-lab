# 0049. A zero-gain allpass is run as the pure delay it is, and diffuser delays stop at two samples

Accepted. Amends ADR-0041, which it completes rather than supersedes.

## Context

ADR-0041 made the diffuser delays fractional and the decay calibration fractional with
them, and that removed most of the density macro's zippering. R19 was left open on the
reading that what remained was ordinary per-block parameter motion, which a smoother on the
plugin's side would fix.

Measuring the remainder one block boundary at a time says otherwise. Away from density 0.20
the residual *is* ordinary motion — step height scales linearly with how far the control
moves in a block, from 0.042 % of output RMS at a density increment of 2e-5 to 5.5 % at
1.3e-3 — and a smoother does fix that. But the worst case was not that, and it was not one
mechanism either. Two discrete, rate-independent events sat in a window a few thousandths
of the axis wide, just above the knee where `line_diffusion` leaves zero:

- **The chain switched between absent and present.** `Allpass::process` returned its input
  at `g == 0`, so the stage was skipped rather than run. Its transfer function at `g = 0`
  is `z^-M`, a pure delay, so skipping it is not the same filter: the whole per-line chain's
  group delay appeared at once when the amount left zero. One boundary, 12.16 % of RMS.
- **The fractional read had a dead zone below two samples.** `DelayLine::tap_cubic` needs a
  tap either side of the pair it interpolates, so it is only valid from two samples up, and
  `Allpass::read` fell through to `tap(d.round())` below that. `update_timing` floored the
  scaled delay at one sample. So the first ~0.7 % of the diffusion axis was read with
  exactly the rounding ADR-0041 set out to remove, and that is where the macro's sweep
  starts. Each of the 64 per-line stages made one whole-sample jump as its delay crossed
  1.5, clustered over density 0.2001 to 0.2070 and worth 2 % to 28 % of RMS apiece.

The dead zone is the part worth remembering, because it failed silently. Nothing errored,
no debug assertion fired, and the whole test suite passed with the floor at one sample
while the bottom of the sweep stepped. ADR-0041 fixed the rounding it could see.

The two are also not separable. Flooring the delay at two samples removes the dead zone but
doubles the switch, from 12.16 % to 33.74 %, because the stage then injects eight samples a
line rather than four. Either both change or neither usefully does.

## Decision

`Allpass::process` returns the delayed sample at `g == 0`, reading before writing exactly as
the general path does. The branch stays, but as an optimisation that skips the arithmetic
`g = 0` annihilates and nothing else — the same filter, fewer instructions.

Both diffuser chains floor their scaled delay at `allpass::MIN_INTERPOLATED_DELAY`, which is
two samples, named in `allpass` because the constraint is a property of the read and not a
choice the FDN makes. `update_timing` counts the chain into `loop_length` at every amount,
zero included, since the signal now travels it either way.

## Alternatives

**A smoother on `late_density`, as R19 proposed.** It fixes the ordinary motion and reaches
neither quantisation, by the same argument ADR-0041 made: a quantised step is the same
height however slowly the control approaches it. It is still worth having — a 0.02-wide
density jump through a 150 ms block-rate smoother falls from 144.58 % of RMS to 1.18 % —
but it is the smallest of the three and belongs after them.

**Lowering `tap_cubic`'s bound to one sample.** Rejected: it would read `tap(0)`, which
`DelayLine` documents as the slot about to be overwritten, so the interpolation would take
one point from the far end of the buffer. Reordering the read and write to make `tap(0)`
meaningful would change every caller's delay by a sample.

**Keeping the bypass and flooring at two samples.** Rejected on measurement: the knee's
worst boundary goes up, not down, for the reason above.

**Crossfading the chain in as the amount leaves zero.** Rejected under ADR-0029, which wants
a structural obstruction before two signal paths are allowed to exist at once. There is no
obstruction here — the stage can simply be run.

## Consequences

The clean end of the spine arrives a fixed eight samples late per line, and the input chain
eight samples late, where before it arrived immediately. That is 0.17 ms, against line
delays of 23 to 127 ms, and it is a constant rather than a step — which is the whole point,
and is what `diffusion_lengthens_the_loop_and_zero_diffusion_costs_only_the_floor` now
asserts.

**Cost.** Stages that used to be skipped now do a delay-line read and a write: 2.7 ns a
stage a sample, linear from 4 to 64 stages. Zero diffusion is only reachable below density
0.20, where the spine asks for at most 8 lines, so the most this adds is 32 per-line stages
and 8 input stages, about 108 ns/sample, and at density 0 it is 12 stages. Above density
0.35 it adds nothing, because both chains were already running. This figure is measured with
both paths in one binary; a figure of 1.54x quoted earlier came from the `measure` bin's
denormal benchmark, which times one run per invocation and carries enough between-build bias
to read 1.39x on a configuration where the hot path is identical. That benchmark supports
the denormal *ratio* it was written for and not cross-build throughput.

**What it bought.** Line diffusion's worst boundary, as a percentage of output RMS:

| sweep | before | after |
|---|---|---|
| 1 s | 37.64 % | 18.54 % |
| 4 s | 24.40 % | 6.22 % |
| 16 s | 24.80 % | 1.95 % |

and the figure is rate-dependent again, which is what matters more than its height: the
worst boundary no longer pins to density 0.200 at every rate but wanders, which is the
signature of ordinary motion and the thing a smoother can now finish.

Decay is unmoved — every band within 0.6 % at a 2 s request — because the calibration reads
the true fractional loop length (ADR-0042). Early echo density rises slightly at some
landmarks, as it did under ADR-0041 and for the same reason, and the pair `--regions` flags
went from Ambience with Hall in four layouts of five to three. Two changes to this control
now, neither about landmarks, and the flagged pair has moved under both; README says why
that is an argument about the measure rather than about the regions.

## Evidence

`--bin zipper` for the tables above, which only became trustworthy once it stopped settling
at a different density from the one its sweep starts at. `--bin topology` and the ring test
both predicted tap positions from cumulative bare delays, which was right only while a
bypassed chain contributed none; both now sum loop lengths. Mutation-tested: returning the
input at `g == 0`, or writing before reading in that branch, each fail
`a_zero_gain_allpass_is_a_pure_delay_and_not_a_bypass` and
`the_zero_gain_branch_agrees_with_the_general_path_beside_it`; a floor of one sample fails
`no_diffuser_delay_ever_drops_below_the_interpolating_bound`, which exists because nothing
else catches it.
