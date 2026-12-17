# allpass

Three allpass forms. Unit magnitude at every frequency is all they share, and it is what none of them is for: what distinguishes them is where the phase goes and what sets it.

| Form | Phase set by | What it is for |
| --- | --- | --- |
| `SchroederAllpass` | a delay length `M` | spreads a transient over M samples without colouring it |
| `LatticeAllpass` | a coefficient, one sample of state | a half-turn phase swing, so a notch sits where a delay line cannot reach |
| `StretchedAllpass` | a coefficient and a delay `k` | folds the first-order curve into k lobes, so group delay peaks at an *interior* frequency |

A stretch of one is bit-identical to the plain lattice section, which a test asserts, so the third form is a generalisation of the second rather than a fourth thing.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### One numerator, read backwards

```text
    Schroeder    H(z) = (-g + z^-M) / (1 - g z^-M)
    lattice      H(z) = ( a + z^-1) / (1 +  a z^-1)
    stretched    H(z) = ( a + z^-k) / (1 +  a z^-k)
```

In each the numerator is the denominator's coefficients reversed, which is what makes `|H| = 1` at every frequency for any `|g| < 1`: evaluating on the unit circle, numerator and denominator are complex conjugates of each other up to a pure delay. Nothing an allpass does is visible in a magnitude response, so every claim about one is a claim about phase or about time.

The Schroeder section's poles sit at radius `g^(1/M)`, so stability is `|g| < 1` whatever `M` is, and its mean group delay is exactly `M`: a chain of them in a feedback path lengthens the loop by the sum of its lengths, which is a fact the FDN pays for in its decay calibration and a delay pays for in its timing (`../../effects/stereo_delay/README.md`).

### The precursor

The Schroeder impulse response begins with `-g` at **zero** delay, before anything the delay line holds. A chain of `D` sections therefore passes `g^D` of its input straight through undelayed. In a sixteen-line network with a mixing matrix that copy is buried; in a single delay line it arrives ahead of the repeat as a pre-echo, which is why a delay's diffusion ceiling is a fraction of the network's.

### Where the lattice section puts its half turn

The first-order section's phase runs from 0 at DC to half a turn at Nyquist, passing a quarter turn at

```text
    w_break = 2 arctan((1 - a) / (1 + a))
```

Group delay is `(1 - a^2) / (1 + 2a cos w + a^2)`, which tends to `(1 - a)/(1 + a)` at DC and `(1 + a)/(1 - a)` at Nyquist. So raising the coefficient *lowers* the delay at low frequencies and raises it near the end of the band: the coefficient trades skirt against peak and is not a depth.

Two sections make a half turn at the break, and a half turn against an undelayed copy cancels, which is the phaser (`../../effects/README.md`). The break's position is `arctan` in frequency and so lands at ratios no delay line produces, which is the obstruction that earned the second form.

### What the stretch does

Replacing `z^-1` with `z^-k` replaces `w` with `kw` throughout, so the first-order curve is traversed `k` times across the band and the group delay is `k` times the first-order one at `kw`. Its maxima land where `cos kw = -1`, that is at

```text
    f = fs / 2k,  3 fs / 2k,  5 fs / 2k, ...
```

The first of those is an **interior** maximum, which neither of the other two forms has at any length or coefficient, and `k = fs / 2 fC` places it on a wanted transition frequency. The higher lobes are real and are what pairs the cascade with a lowpass.

### Why a fractional read has to be better than linear

A linear interpolator is a two-tap FIR whose magnitude response nulls at Nyquist as the fraction approaches half a sample. Inside a feedback loop that loss compounds on every pass, so an interpolator chosen for cost shows up as a tail that darkens. Cubic is flat enough over the band that the compounding is small, and it is exact at integer delays, which is what lets the integer branch be an optimisation rather than a different filter.

## References

- Schroeder, "Natural Sounding Artificial Reverberation", JAES, 1962. The section and its precursor.
- Dattorro, "Effect Design Part 1: Reverberator and Other Filters", JAES, 1997. Diffusion as a chain of these in a loop.
- Smith, *Physical Audio Signal Processing*. The lattice form, and allpass chains as dispersion.
- Laakso, Välimäki, Karjalainen and Laine, "Splitting the Unit Delay", IEEE Signal Processing Magazine, 1996. Fractional-delay interpolator responses, and what linear costs.

## Decisions

### Diffuser delays are fractional and read cubically

`Allpass::delay` is an `f32` read with `DelayLine::tap_cubic`, and `feedback_gain` takes a fractional length.

Whole-sample delays made the density macro step. Both diffusion targets ended in `set_delay(scaled as usize)`, so every allpass delay truncated and re-landed as the macro swept it, and the step heights were rate-independent: sweeping sixteen times slower left them within a few per cent. **A quantised step is the same height however slowly the control approaches it**, so no smoother could have reached it, which is the reason the fix had to be in the read.

Fractional delays alone fix only the input chain, 14.21 % of output RMS down to 2.23 %. The per-line chain also needed the decay gain to stop rounding `loop_length`: the loop length is fractional once the delays inside it are, and the gain held still across 1337 of 2000 steps of a diffusion sweep and then jumped, two thirds of the control quantised.

Cubic rather than linear for the reason in the mathematics above, measured in the loop: linear took the 8 kHz band from 0.959 s to 0.808 s against cubic's 0.940 s, a sixth of the decay at the top.

The cost is accepted. The FDN went from 302.64 to 584.01 ns/sample with denormal flushing on, 1.93x, or 2.8 % of one core at 48 kHz against 1.5 %; a four-tap read in 64 per-line and 16 input allpasses is where it goes. Doubling a small number to make the project's main macro usable while moving is the trade.

### A zero-gain allpass is the pure delay it is, and the delay floors at two samples

`Allpass::process` returns the delayed sample at `g == 0`, reading before writing as the general path does, and both diffuser chains floor their scaled delay at `MIN_INTERPOLATED_DELAY`. The branch stays as an optimisation that skips the arithmetic `g = 0` annihilates, and nothing else.

Two rate-independent events sat in a window a few thousandths of the density axis wide, just above the knee where `line_diffusion` leaves zero, and they are not separable.

- **The chain switched between absent and present.** `Allpass::process` returned its input at `g == 0`, so the stage was skipped. Its transfer function there is `z^-M`, a pure delay, so skipping it is a *different filter*: the whole per-line chain's group delay appeared at once as the amount left zero. One boundary, 12.16 % of RMS.
- **The fractional read had a dead zone below two samples.** `tap_cubic` needs a tap either side of the pair it interpolates, so it is valid from two samples up, and `Allpass::read` fell through to `tap(d.round())` below that while `update_timing` floored at one. The first ~0.7 % of the diffusion axis was read with exactly the rounding the decision above removed, and that is where the sweep starts: each of the 64 per-line stages made one whole-sample jump as its delay crossed 1.5, worth 2 % to 28 % of RMS apiece.

The dead zone failed silently. Nothing errored, no debug assertion fired, and the suite passed with the floor at one sample while the bottom of the sweep stepped.

Fixing one alone makes the other worse: flooring at two samples with the bypass kept takes the knee's worst boundary from 12.16 % to 33.74 %, because the stage then injects eight samples a line rather than four.

`update_timing` counts the chain into `loop_length` at every amount, zero included, so the clean end of the spine arrives a fixed eight samples late per line. That is 0.17 ms against line delays of 23 to 127 ms, and it is a constant rather than a step, which is what `diffusion_lengthens_the_loop_and_zero_diffusion_costs_only_the_floor` asserts.

**A chain whose stages sit at full length may not be bypassed**, because the chain then appears and disappears as the amount leaves zero. A chain whose lengths scale from the interpolation floor may be, because by zero it has shrunk to a few two-sample stages; that is the arithmetic the delay's own chain relies on.

Cost: stages that used to be skipped now do a read and a write, 2.7 ns a stage a sample, linear from 4 to 64 stages. Zero diffusion is only reachable below density 0.20, where the spine asks for at most 8 lines, so the most this adds is about 108 ns/sample and at density 0 it is 12 stages. Above density 0.35 it adds nothing.

What it bought, as line diffusion's worst boundary in percentage of output RMS:

| sweep | before | after |
|---|---|---|
| 1 s | 37.64 % | 18.54 % |
| 4 s | 24.40 % | 6.22 % |
| 16 s | 24.80 % | 1.95 % |

The height matters less than the rate dependence: the worst boundary no longer pins to density 0.200 at every rate but wanders, which is the signature of ordinary parameter motion and the thing a smoother can finish. Away from the knee the residual is already that, scaling linearly with how far the control moves in a block, 0.042 % at a density increment of 2e-5 to 5.5 % at 1.3e-3.

Decay is unmoved, every band within 0.6 % at a 2 s request, because the calibration reads the true fractional loop length (`../../fdn/README.md`). Early echo density rises slightly at some landmarks, and the pair `--regions` flags has moved under both of these changes; a flagged pair that a small DSP change can swap is evidence that the distinctness measure is blind rather than that the landmarks are wrong.

`--bin zipper` has the tables, and only became trustworthy once it stopped settling at a different density from the one its sweep starts at. Mutation-tested: returning the input at `g == 0`, or writing before reading in that branch, each fail `a_zero_gain_allpass_is_a_pure_delay_and_not_a_bypass` and `the_zero_gain_branch_agrees_with_the_general_path_beside_it`; a floor of one sample fails `no_diffuser_delay_ever_drops_below_the_interpolating_bound`, which exists because nothing else catches it.
