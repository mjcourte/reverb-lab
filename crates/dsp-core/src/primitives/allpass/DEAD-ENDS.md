# allpass: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### A smoother on the density control, instead of fixing the read

**The idea.** The zippering is parameter motion, so smooth the control.

**Why it is closed.** It reaches ordinary motion and no quantisation at all: a quantised step is the same height however slowly the control approaches it, which the rate sweeps show directly, the step heights holding within a few per cent across a sixteen-fold change of rate. The smoother is still worth having, a 0.02-wide density jump through a 150 ms block-rate smoother falling from 144.58 % of RMS to 1.18 %, but it is the last of the three fixes and not the first.

**Re-run it with** `--bin zipper`.

### Lowering the cubic interpolator's bound to one sample

**The idea.** The dead zone below two samples exists because `tap_cubic` refuses to read there, so let it.

**Why it is closed.** It would read `tap(0)`, which `DelayLine` documents as the slot about to be overwritten, so one of the four points would come from the far end of the buffer. Reordering the read and the write to make `tap(0)` meaningful changes every caller's delay by a sample.

### Keeping the bypass and flooring the delay at two samples

**The idea.** The two faults at the diffusion knee are independent, so fix the cheaper one.

**Why it is closed.** Measured, and it goes the wrong way: the knee's worst boundary rises from 12.16 % to 33.74 % of RMS, because a stage floored at two samples injects eight samples a line rather than four when the chain appears. Either both change or neither usefully does.

**Re-run it with** `--bin zipper`.

### Crossfading the chain in as the amount leaves zero

**The idea.** Fade between the bypassed and the running chain over the first part of the axis.

**Why it is closed.** ADR-0029 wants a structural obstruction before two signal paths exist at once, and there is none here: the stage can simply be run, which is what it now does.

## Retracted

### A 1.54x figure for the cost of running the zero-gain stages

The figure came from the `measure` bin's denormal benchmark, which times one run per invocation and carries enough between-build bias to read 1.39x on a configuration whose hot path is identical. It supports the denormal *ratio* it was written for and not cross-build throughput. The cost in `README.md` is measured with both paths in one binary.
