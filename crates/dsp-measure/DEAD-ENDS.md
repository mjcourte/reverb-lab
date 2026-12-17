# dsp-measure: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what the crate measures and how the figures are defined.

### Autocorrelating the log spectrum to find a comb

**The idea.** A comb is periodic in frequency, so autocorrelate the log spectrum and take the largest peak.

**Why it is closed, and it was wrong twice.** Neighbouring bins of any spectrum correlate, so the autocorrelation falls away monotonically from lag zero and its maximum is whatever lag the search starts at. Detrending with a moving average moved the figure without fixing it. Both versions read the Flange preset, a 3 ms delay whose comb is 333 Hz, as a period of tens of milliseconds, which was the search floor and nothing else.

**The general lesson.** A statistic with a shoulder at the edge of its own search range reports the edge. A sinusoidal projection has no such shoulder, because a smooth trend is orthogonal to every candidate and so cannot win; `the_instrument_finds_a_comb_it_was_given` is the check that the delay put in comes back out.

**Re-run it with** `--bin flange`, `--bin chorus`.

### Point-sampling the echo-density profile

**The idea.** Ask for the density at a time and act on the number.

**Why it is closed.** A window is 25 ms wide and a sparse response may or may not happen to have an echo in it. Measured along the density spine, point samples at 150 ms read 0.305, 0.194, 0.286 and 0.118 at four adjacent settings, which looks like a broken curve rather than the sampling artefact it is. `mean_density` over a range is the figure to act on, and `density_at` stays for reading a profile rather than for deciding anything.

**Re-run it with** `--density-sweep`.

### A broadband T60

**The idea.** One decay figure for the whole tail, which is what a single Schroeder fit gives.

**Why it is closed.** A damped tail is a sum of bands decaying at different rates, so the broadband curve bends, and where the T30 window lands on that bend depends on how much spectrum there is to integrate. That makes it a function of the sample rate: 44.1 kHz against 192 kHz reads 20.4 % shorter at a 1 s request, 14.5 % at 2 s and 10.1 % at 3 s, while every octave band held within a few per cent of its own value throughout. It is still printed, and is still usable for comparing two settings at one rate, which is all `matrixmod` and `topology` ask of it. ADR-0023 is the rule.

**Re-run it with** the default run at two sample rates.

### Stepping the centre frequency to get resolution

**The idea.** Measure T60 in sixth-octave steps with `octave_band` to see a tail's roughness in finer detail.

**Why it is closed.** `octave_band` filters an octave wide, so adjacent readings were almost the same signal and comparing each with its neighbours' median returned 0.0 % roughness at every setting, including settings that plainly differed. Resolution comes from the filter's bandwidth, not from how finely the centre frequency is stepped, so `--bin ringing` uses cascaded Q=30 sections instead.

**Re-run it with** `--bin ringing`.

### Normalising a glitch height against the run's own median

**The idea.** Report a block boundary's error against the median error of the same run, so each target is scored against its own quiet.

**Why it is closed.** A target that leaves the tone otherwise untouched has a tiny median, so dividing by it inflates that target's ratios and makes targets incomparable: `lines` scored 222x partly for being clean between its steps. A percentage of output RMS is absolute, comparable across targets, and the quantity audibility follows.

**Re-run it with** `--bin zipper`.

### Settling a sweep at a density the sweep does not start from

**The idea.** Settle the network at the fixed density the unswept targets hold, then start the sweep.

**Why it is closed.** The first measured block then steps from the settle's density to the sweep's start, so part of the reading is the wake of the bin's own setup: scatter read 2.13 to 2.33 % of RMS that way against the floor when settled at the sweep's start. Inflated figures are the smaller cost. A bin that measures its own setup makes a fix that worked look like one that did not, since the artefact stays the same size once the real mechanism is gone, which is why the worst boundary's position is reported beside its height.

**The general lesson.** A measurement whose transient comes from the harness cannot falsify a claim about the thing measured.

**Re-run it with** `--bin zipper`, whose floor row is the check.

### Predicting a settled output by linear extrapolation

**The idea.** Flag a discontinuity by extrapolating the previous two samples and taking the residual.

**Why it is closed.** Linear extrapolation carries the sine's own curvature, which at 1 kHz is a 2.8 % floor and buries every target quieter than that. The exact recurrence for a sampled sinusoid, which an LTI network fed a sine satisfies to numerical noise, has no such floor.

**Re-run it with** `--bin zipper`.

### Tests inside the bins

**The idea.** A measurement is a claim, so let the bin that makes it assert it.

**Why it is closed.** Every time a bin carried a test, the thing under test belonged in the lib and moved there, so no bin holds one and `--lib` is the whole suite. A bin prints a table and the reader draws the conclusion.

## Retracted

### Brightness is a spectral centroid

It was called one while it lived in the `throb` bin and it is not one. It is the share of tail energy above 1 kHz: one subtraction and two sums, which is enough to say whether two tails are equally dark and is the only question it is asked. A centroid would weight every bin by its frequency and move with the noise floor at the top of the band.
