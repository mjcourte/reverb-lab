# fdn

The feedback delay network, and the matrix that stirs it. `network` is the loop: input diffusers, per-line delay, allpass chain, damping, gain, mixing matrix, per-line pan. `mixer` exists for `network` alone and holds the feedback matrix `A`.

Scatter is the delay-to-reverb axis (ADR-0028). At the identity the network is a bank of independent delay lines; opened up it is a reverb. Everything in this folder is in service of making that one axis continuous and safe to turn.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### The network

An FDN is `n` delay lines joined by three pieces of routing: an input vector `b`, a feedback matrix `A`, and an output vector `c`. Writing the per-line state as `s` and each line's own transfer as the diagonal `G(z)`, which is delay, allpass chain, damping and gain,

```text
    s = A G(z) s + b x,        y = c^T s
```

so the loop's behaviour is `A G(z)` raised to the pass count, and `b` and `c` are applied once each.

### Orthogonality is what makes scatter safe

`A` is applied on every pass, so after `k` passes the signal has been multiplied by `A^k` and `A`'s eigenvalues raised to the `k`-th power. An eigenvalue above unity diverges; one below adds decay nobody asked for. Keeping `A A^T = I` makes `||A s|| = ||s||` at every setting, so the matrix cannot change the mean decay rate and all decay comes from the explicit per-line gain. `every_line_count_and_scatter_is_orthogonal` checks it at every line count and scatter setting, and Freeze rests on it holding in the middle of the axis as well as at the corners.

### The scatter path is a matrix exponential

Scatter has to travel from the identity to a well-mixed matrix without leaving the orthogonal group anywhere along the way. For skew-symmetric `K`, with `K^T = -K`,

```text
    A(s) = exp(s K)
```

is orthogonal for every `s`, equals the identity at `s = 0`, holds determinant +1 throughout, and passes no singularity. A Gram-Schmidt pass afterwards makes orthogonality exact whatever order the series is truncated at. The generator is `exp(s * theta(n) * K / sqrt(n-1))` for one fixed `K` of unit entries with pseudo-random signs, so three things are free: the angle, the sign seed, and which pairs `K` couples. Only the angle has anything left in it.

Determinant +1 throughout is what forces the ring construction below: nothing in the other component of `O(n)` is reachable by a continuous path from the identity.

### Ring routing

A ping-pong is a cyclic permutation of the lines. The plain cycle over `m` lines has determinant `(-1)^(m-1)`, so at even `m` it sits outside `SO(m)` and no continuous energy-preserving path reaches it. The negacyclic shift, the last line returning to the first with inverted polarity, has determinant +1 for even `m`, and eigenvalues the `m`-th roots of −1, none of which is −1 itself. Every eigenvalue therefore sits in a conjugate pair and a real fractional power exists, which is what makes ring amount a control rather than a switch. Odd ring lengths use the plain cycle.

More generally a shift-by-`k` permutation on `n` lines has `gcd(k, n)` disjoint cycles and determinant `(-1)^(n - gcd(k, n))`, so about half are continuously reachable: on 16 lines, the shifts by 2, 4, 6, 8, 10, 12 and 14. Negating one row of the single-cycle ring also gives +1. `--bin topology` computes the table; the derivation of the fractional power is in `cycle_power`'s doc comment.

At even ring lengths full ring amount inverts polarity once per lap. It is audible at two lines, where it helps by breaking the period-two symmetry that makes short rings ring; at sixteen, damping and diffusion have smeared the signal long before the lap completes.

### What the decay gain calibrates

A line's per-pass gain is solved from its own loop length, `g = 10^(-3L/(T60 fs))`, with `L` the delay plus the diffuser delays. A stable allpass of order `M` has mean group delay `M`, so the chain inside the loop lengthens it by the sum of its delays and the gain must be computed from that total.

The word "mean" is the whole of it. A line is a delay of `L`, a chain of Schroeder allpasses of delays `m_i` at coefficient `g`, and the gain `gf`. Its poles are the zeros of

```text
    P(z) = z^L * prod_i (z^m_i - g)  -  gf * prod_i (1 - g z^m_i)
```

which is monic of degree `L + sum(m_i)` with `P(0) = -gf`. The product of the root magnitudes is therefore `gf` exactly, whatever `g` is and however many allpasses there are, so the geometric mean pole radius is `gf^(1/loop)`, which is what `feedback_gain` solves for. The correction is exact, and exact on the mean alone.

What the allpass coefficient changes is the spread. Root-found on a scale model of the shipped geometry, for a 2 s request:

```text
 diffusion    gmean r      T60 mean   T60 fast   T60 slow
 0.00       0.9999280        2.000      2.000      2.000
 0.20       0.9999280        2.000      1.769      2.386
 0.40       0.9999280        2.000      1.586      3.030
 0.60       0.9999280        2.000      1.440      4.317
 0.65       0.9999280        2.000      1.408      4.869
 0.80       0.9999280        2.000      1.323      8.179
```

The mean does not move at the seventh decimal while the slowest mode goes from 2.0 s to 8.2 s. A Schroeder fit follows the slow end of that spread, so a correctly calibrated line measures long, at one line and with no matrix at all. The spread is scale-invariant to about a per cent at twice and four times the delay lengths, so no choice of `size` escapes it. Coupling the lines narrows it: energy leaves a line where a mode is slow for one where it is fast, which is why opening scatter makes the measurement better and looks from outside like scatter setting the decay.

T60 here is a mean and the tail is longer than it. That is a property of allpass diffusion rather than of this implementation, and arguably the right behaviour, since a room's modes do not share a decay rate either. Anyone comparing this against an undiffused reverb at the same setting will hear ours as the longer one. `--bin decayspread` has the five tables: the isolated line, the scatter-by-diffusion grid, the fit-window sweep, the spine, and the pole radii with the scale-invariance check.

### Mode density

Jot's criterion: total delay should be at least about `0.15 * T60` or the tail is heard as discrete modes rather than a wash (`util::min_total_delay_secs`). It is a statement about total delay, not about line count, so very long decays want longer lines rather than more of them.

### Lengthening one band without unsettling the loop

A line loses `L(f)` dB a pass, from its decay gain, its damping pole and its bass shelf. A bell of `L (1 - 1/m)` dB at `f` leaves `L / m`, so that band decays `m` times slower. It is the bass shelf's `g^(1/m - 1)` narrowed to one band, and it keeps the shelf's property: `L / m` is above zero for every finite `m`, so the band can come as near a freeze as `m` allows and never reach one.

That is a statement about a bell's centre, and the loop has to be below unity everywhere. With the mixer orthogonal and the allpasses lossless, a sufficient condition is that every line's own per-pass magnitude is below one at every frequency, and a bell can break it two ways: its skirt can reach a frequency where the loop loses less than at its centre, and two bells' skirts can add.

A bell is `x + (G - 1) bp(x)` over a unity-peak bandpass, whose power is exactly `(G^2 + v^2) / (1 + v^2)` at the bandpass's warped offset `v = Q (W - 1/W)`, `W = tan(w/2) / tan(w0/2)`. So what a neighbour adds at a centre has a closed form, and `ln(1 + x) <= x` bounds it from above without a logarithm. Each bell is lowered by that bound over its neighbours, taken from their lone heights, which are at least what they will be. No two live bells may sit closer than three bandwidths, the factor is capped at 8, and the loss is read at the centre: the cap leaves `L / 8` of margin, and the damping pole and the shelf are too gentle to spend it across a bell.

`a_lengthened_loop_stays_below_unity_at_every_frequency` sweeps a row of eight bells packed as close as they may be, at the cap, over three decays, three dampings, three bass settings and four placements, on every line and at a hundredth of a bandwidth: the largest per-pass gain anywhere is 0.99973. Without the neighbour bound it is 1.0024, at 91 Hz.

## References

- Schroeder, "Natural Sounding Artificial Reverberation", JAES 1962. The allpass section used for diffusion.
- Stautner and Puckette, "Designing Multi-Channel Reverberators", Computer Music Journal, 1982. The feedback-matrix formulation.
- Jot and Chaigne, "Digital Delay Networks for Designing Artificial Reverberators", AES 1991. Per-line damping and the energy-decay argument.
- Jot, "An Analysis/Synthesis Approach to Real-Time Artificial Reverberation", ICASSP 1992. The mode-density criterion.
- Dattorro, "Effect Design Part 1: Reverberator and Other Filters", JAES 1997. In-loop allpass diffusion.
- Rocchesso and Smith, "Circulant and Elliptic Feedback Delay Networks for Artificial Reverberation", IEEE Transactions on Speech and Audio Processing, 1997. Circulant matrices, and why a circulant mixes widely and still leaves the tail periodic.

Project-wide records this folder leans on: ADR-0012 on measuring with more than one method, ADR-0018 on tests owning their tables, ADR-0023 on quoting decay per band, ADR-0028 on delay and reverb being one structure.

## Decisions

### Expose the input and output vectors, never the feedback matrix

`b` and `c` take any values at all; `A` is never editable element-wise. The asymmetry is the per-pass argument above: `b` and `c` change only level and imaging, while a single editable cell of `A` is enough to diverge or to add unasked-for decay. What the user gets instead is the scatter axis, constrained to stay orthogonal.

The vocabulary follows. `A` is a type, `Mixer`, with a `Topology` enum naming its settings. **"Topology" in this project means only `A`**, so a reader tracing the network will find three distributors and only one of them under that name. `b` and `c` are per-line gain arrays inside `Fdn`, assembled in the `process` loop and owned by nothing. Per-line pan lives in `c` and is therefore unconstrained, continuous and unlimited: panning a line cannot affect its decay or the network's stability.

**`b` and `c` are unconstrained, not independent.** Both are derived from shared state, and some of that state belongs to `A`:

* Per-line pan is `c`, and `b` reads the same pan values, since input stereo placement is `placed_i = mid - side * pan_i`. `b` is an n×2 matrix, not a column.
* Input focus feeds one line per ring, so the shape of `b` depends on `A`'s group count.

Pan assignment and the input vector are therefore both recomputed whenever the topology changes, not only when their own controls move. The failure this permits is not instability but a routing that starves or cancels: with the rings collapsed onto opposite sides and the input placed by pan, the focused line can sit exactly where its own placement term cancels it. Freedom in `b` and `c` is freedom from the stability analysis, not from analysis. `focus_feeds_one_line_per_ring_and_keeps_the_energy` pins the shape of `b` against the group count and has to set focus before the topology, since the other ordering recomputes the vector anyway. `a_dual_mono_tail_passes_one_side_through_its_own_ring` is the test that asserts audio comes out, which no orthogonality argument covers.

### Generate a dense matrix, and apply it as a dense product

`A` is built dense when a parameter changes and applied as a dense matrix-vector product once per sample. The classical cheap choice, a butterfly computing a Hadamard mix in `n log n` adds, covers only power-of-two counts where `Mixer::new` takes any count up to `MAX_LINES`, and gives one fixed mix where scatter needs a continuous path from the identity. A fixed structure cannot be a knob.

The cost is `n^2` multiply-adds per sample, 256 against 64 at 16 lines, which `--bin matvec` measures at 11 % of the network.

### Dispatch the matrix-vector product to const-generic code

`Mixer::apply` dispatches once per sample on the line count to a `const`-generic body, so both loop bounds are compile-time constants. The inner bound is the whole of it: a runtime trip count stops LLVM unrolling and vectorising the inner product, and fixing only the row bound measures 70.29 ns against 70.44. The cost was never the arithmetic.

Roughly 2.8x faster at four lines, 1.9x at eight, 1.8x at sixteen. Five instantiations cover every reachable count because line counts are powers of two (ADR-0015); the fallback arm is unreachable and deliberately slow rather than wrong. **The shape is load-bearing and fragile to tidying**: folding the match back into one loop over `self.n` silently restores the original cost. `--bin matvec` keeps every variant, including the losers.

### The rotation angle that mixes best depends on the line count

`BEST_ANGLE` is a measured angle per line count, so that `scatter = 1` is the best mixing that count can do. A rotation of `pi/2` in a plane is not a mix but a signed permutation, carrying energy from one line to another instead of spreading it across them, and a single shared `pi/2` made mixing peak partway along the control and fall back:

```text
 4 lines    scatter   0.0   0.2   0.4   0.6   0.8   1.0
            fan-out  1.00  1.22  2.04  2.70  1.76  1.21
```

Fan-out is `1/sum(a^4)` on a unit-norm row, reading 1 for a permutation and `n` for all-to-all. The angle is tabled rather than derived: the optimum moves with the line count in a way the `sqrt(n-1)` normalisation does not capture, from `0.285 pi` at 4 lines to `0.387 pi` at 16, and it is specific to `GENERATOR_SEED`.

The table is owned by testing the property, not the figures. `mixing_rises_to_a_maximum_at_full_scatter` asserts that fan-out never falls as scatter rises and that nothing beats full scatter, which no entry can be moved without breaking. `two_lines_mix_as_well_as_two_lines_can` anchors it against the analytic answer for one plane: 45 degrees, both entries `1/sqrt(2)`, fan-out exactly 2. Changing `GENERATOR_SEED` invalidates the table, and the tests fail rather than the mixing quietly degrading.

**Echo density does not follow fan-out all the way down.** The two objectives agree to within 2 % at 8 and 16 lines and part company below: at 4 lines echo density peaks near 0.70 and reads 0.31 at full, against a 0.44 peak. Fan-out is the basis because it is a property of the matrix, the thing scatter controls: exact, cheap to re-derive in a test, and independent of size, damping, diffusion and sample rate, none of which echo density is. Of the nine landmark regions only Chamber's mixing time moves at all, 78 to 72 ms, because the density spine brings diffusion with it and a diffused tail is already mixed. The audible difference is concentrated at the delay end of the continuum and in any setup whose line count has been capped by hand.

### Sixteen lines is the ceiling, and density comes from diffusion

`MAX_LINES` is 16, storage is always allocated for that many, and there is no mechanism for more. Eight is the usual minimum for a convincing tail and sixteen is where most commercial FDNs sit. Memory is not the constraint, sixteen lines of 100 ms at 48 kHz being about 300 KB. Two other things are: more lines make the delay-length distribution harder to tune, since every length has to stay distinct and mutually prime, and long decays need longer lines rather than more of them to satisfy the mode-density bound.

**So if sixteen lines sound thin, the fix is nested allpass diffusion inside each line, not thirty-two lines.** A bare 16-line FDN sounds grainy and slightly metallic; a Dattorro plate sounds lush with four lines, and the difference is the allpasses. The rings measurement makes the case harder than the argument did: at sixteen lines echo density is flat to within noise at every ring count, and sixteen groups of one line, sixteen parallel combs with no inter-line mixing at all, measure the same density as one fully mixed ring of sixteen. Density is made by the per-line allpasses, not by how many lines exchange energy. What ring count actually moves is L/R correlation.

With ADR-0015's restriction to powers of two the reachable counts are 1, 2, 4, 8 and 16. The ceiling is a CPU budget rather than a sound control: `Lines (Max)` caps what the density macro may use, and the macro still makes its whole journey within whatever cap is set (`../controls/README.md`).

### Four allpasses per delay line

`DIFFUSERS_PER_LINE` is four, a compile-time constant. The literature suggests four to eight for an input chain; the question was what a per-line chain gains, and the answer is a failure rather than a ratio: at density 0.5 on eight lines, one and two diffusers never reach the mixing threshold at all.

```text
  count   mixing time, 16 lines, full density   density at 50 ms
      1                                155 ms              0.637
      2                                150 ms              0.765
      3                                 95 ms              0.919
      4                                 55 ms              0.962
```

**The methodology matters more than the numbers.** Mixing time is a threshold crossing, so it jumps about and 155 against 150 is noise; echo density at a fixed time is monotonic. The decision rests on the density column, and the mixing-time column is shown because omitting it would hide that it disagrees. `--bin diffusers` is the measurement.

The cost is 242 to 341 ns a sample, 1.21 % of a core becoming 1.64 %. It also moves T60, which is real and not hidden: measured decay drifts from 1.68-1.79 s to 1.64-1.74 s against a 2.0 s request, because allpasses sit in the feedback loop and lengthen the loop the decay gain is calibrated against. The clean end is unaffected: density 0.0 to 0.2 still never mixes, which is what it is for.

Sweeping the count is a rebuild rather than a knob, deliberately: a runtime control would multiply the state every line carries for a parameter nobody sets twice.

### Modulate the matrix for movement without pitch movement

A static tail is heard as ringing even when it is spectrally smooth, so it needs movement. Modulating the delay lengths resamples, and in a feedback loop every pass resamples again: measured on a settled tone, 0.5 ms of depth produced 59.7 cents of spread across a three-second tail against the 3.8 cents a single pass predicts, fifteen times over. The modulation default is 0.15 ms as a result.

Matrix modulation sweeps the mixer's rotation axis instead. Because `A` is orthogonal at every setting, rotating the state vector moves the sound while resampling nothing: 0.082 cents of pitch spread per per cent of envelope movement against delay modulation's 2.28, about 28 times less, holding energy to +0.08 dB at full depth across all three topologies. That energy figure is the losslessness test; the steady-tone level and the fitted T60 both move for reasons that are not leaks. `--bin matrixmod` is the measurement. The matrix and spread oscillators take the same Shape, Skew, Bias and Jitter as the line's, and none of them can break this, because the wave stays inside ±1 and so inside the reach the base is pulled in by: a square, skewed, biased or fully jittered matrix cycle at depth 0.9 moves the energy by at most 0.073 dB (`a_shaped_matrix_oscillator_moves_the_mix_and_keeps_it_lossless`). `prepare` re-rates and re-phases the line and matrix oscillators rather than rebuilding them, so a wave set before the host initialises is still the wave that plays.

Delay-modulation compounding is wrong for the envelope and right for pitch, which are different statements, and only the second is what these figures support.

**The arithmetic that crashed the audio thread.** Centring a symmetric swing of `depth` inside a 0..=1 axis needs `clamp(depth, 1 - depth)`, whose bounds invert above 0.5. Half the axis is the most a symmetric swing can use, and the control maps its full travel onto that.

### Pan starts the circuit centred, and each ring is rotated by its own index

A ring's pans are three things together: the positions are walked as a star polygon, stepping by `h` near `m/2` and coprime to `m` so consecutive stops land on opposite sides; the phase is a sine, so position 0 starts centred; and each ring is rotated by its own index, so the rings do not all begin in the same place. Two members keep the cosine, since a pair has no circuit to trace and belongs at the extremes.

The mean pan is the wrong statistic to judge any of it by. The mean is zero for any sensible pattern, while the running sum as the walk proceeds is what matters, because the walk decays and whatever it visits first is loudest. `cos(0) = +1` puts every ring's first member hard right, which is exactly where input focus sends the energy. Measured as stereo energy on the impulse response, right-heavy positive:

```text
 rings    cosine    sine    star polygon    sine + per-ring rotation
     1    +0.405   +0.234         +0.274                      +0.064
     2    +0.305   +0.128         +0.305                      +0.128
     4    +0.224   +0.224         +0.224                      +0.224
```

Four rings over eight lines is not fixable here and is not a pan problem: two members a ring means two positions opposite each other, one of them holds line 0, and input focus sends everything to line 0.

### The scattered network leads from neither side

Lines are ordered by length, so a pan pattern whose mean is zero can still lean. A plain right, left, right, left gives one side the shorter line of every pair: that side sounds first at every density, and the ear places the whole tail there even where the two sides carry the same energy. Which side holds the shorter line therefore alternates from pair to pair, and the first pair to arrive takes the innermost position. Right over left in decibels from the first arrival, a mono source, mean over twelve sizes:

```text
 density   plain alternation            as shipped
            5 ms   20 ms  100 ms        5 ms   20 ms  100 ms
    0.05   +4.25   +2.71   +0.68       +1.23   +0.79   -0.60
    0.15   +3.82   +0.57   +0.31       +1.09   -0.42   -0.09
    0.35   +7.92   +0.58   +0.38       +2.08   -0.52   +0.05
    1.00  +41.70   +2.74   +0.57       +2.73   +0.24   +0.07
```

**The cost is the hard-panned source.** Input placement reads the same pans, so the first pair takes a hard left input near the centre. At full density the first 100 ms leans left by 8.6 dB where the plain pattern gave 10.9, and the first 20 ms by 5.5 where it gave 24. A mono source also opens 1 dB narrower over the first 100 ms, and no narrower over the whole tail.

Three alternatives lose. *Swapping sides without moving the first pair in* balances the first 100 ms and leaves the first arrival where it was. *Dealing every pair narrow to wide* costs 5 dB of early width. *Centring the first pair* takes the first arrival to zero, for another 0.8 dB of width over the tail and more of the hard-panned source.

Two lines are not fixable by a pattern: one side has to sound first. The spine is there only at the very bottom of Density. `--bin ringpan` prints both sources along the spine.

### Width past full turns each line's gains, and leaves its pan alone

At full spread most lines still sit well inside the hard positions, so the tail reads 4.5 dB more mid than side and a hardware cloud reads 1.4 (`../../../../docs/experiments/cloud-reverb/`). Past 1, `set_pan_spread` raises every line's side against its mid and renormalises, so the line keeps its power and the level holds. It lives in `c`, costs nothing per sample, and cannot touch decay.

**Dealing the lines nearer the hard positions loses.** It widens as well, but it changes the image of every existing preset, and input placement reads the same pans, so it would move a hard-panned source too.

The far channel takes the line inverted past a hard pan. That costs about 1 dB more in a mono fold at 1.5, and it is why `Settings::apply_to` holds dual mono at 1: a leak between isolated sides is a leak whichever its sign.

### Chosen resonances ring longer inside the loop, and a bell follows its partial

`Fdn::set_resonances` takes resonances keyed by an id, each a frequency, a bandwidth and a factor on its decay time, and puts a bell in every line's loop for each, under the ceiling above. It is the network's half of mjcourte/reverb-lab#151: what already rings, rings longer, and nothing outside the network can do that, because a boost on the output makes a band louder and leaves its decay where it was. Who decides which resonances is the caller's business. The network cannot reach the detector, which sits beside it in the tiers rather than below it.

**A bell follows a tracked partial, not a fixed grid.** #151 was filed with a grid, for the reason `../dynamics/resonance/DEAD-ENDS.md` closes bells that chase peaks. That reason is about a cut sliding under a held signal and the rules for which bell owns which peak. A tracked partial already has an identity, so a bell keyed by it moves only as far as the partial does, and a bell a third of an ERB wide fits the partial where a grid's has to span the gap between centres. `--bin lengthen`, a 220 Hz note of eight harmonics into sixteen lines at 2 s, bells at 3x, the same bells replayed over a noise burst so every band has a decay of its own, mean over three sizes:

| Bells | At the harmonics | Between them |
| --- | --- | --- |
| following the tail's partials | 2.6 to 3.0x, short where the detector let a harmonic go | 1.00 to 1.14x, one band 1.23x |
| on a grid one ERB apart, one ERB wide | 1.3 to 2.9x | 1.1 to 1.8x |
| following the input's partials | 1.6 to 2.2x, the early decay only | 1.0 to 1.3x |
| none, a 6 dB bell on the output instead | 0.95 to 1.05x, and 6 dB louder | 1.00x |

The grid loses both ways: a partial that lands between centres is lengthened less, and a bell wide enough to cover the gap lengthens the bands beside the partial as well. The output boost loses as #151 said it would, and is the reason the bells are in the loop.

**Listen to the tail, not the input.** Bells that follow the input's partials let go a hold time after the note does, which is when the tail starts and when lengthening is wanted. Bells that follow the tail stay on what still rings, and let go when it falls under the detector's floor. That is a loop in the control and not in the audio, which the ceiling holds whatever the control asks. A noise burst with no note in it gives the tail's detector about three partials to follow, and no twelfth of an octave from 200 Hz to 4 kHz moves its decay by more than 1 %.

**What it does not do.** A harmonic the detector stops flagging is not lengthened: in the run above the sixth held a bell for 11 % of the tail's first two seconds, under one id, and rang 1.2 times as long. A lengthened band is also louder while the note is held, by up to 6 dB and in neither direction reliably, because the bell moves the loop's modes near the partial as well as its loss.

**Cost.** 681 ns a sample at sixteen lines with no bells, against 679 for the network before them, because a bell at unity is left out of the loop. One live bell adds about 85 ns and eight add 730, which doubles the network. `cargo bench -p dsp-bench --no-default-features --bench core -- fdn/lengthen`.

## What scatter does, measured

Normalised echo density over the three windows, mixing time, and decay per octave band. 16 lines, 48 kHz, size 1.0, damping 9 kHz, a 2.0 s request, modulation off. Regenerate with `--density-sweep` for the spine's own path, or by sweeping `set_scatter` directly with the rest of the structure held still.

With the diffusers off, scatter alone carries the tail from a row of taps to noise:

```text
 scatter    0.00   0.20   0.30   0.50   0.70   1.00
 NED late   0.18   0.30   0.63   0.90   0.95   0.97
 mix time      -      -  528ms  468ms  398ms  412ms
```

Below about 0.2 there is no mixing time to measure: the tail never becomes diffuse. From 0.7 up the mixing time is flat to the resolution of the measurement.

With the spine's diffusion, every band shortens as scatter rises, by 12 % to 21 %:

```text
 scatter     125Hz  500Hz  1kHz   4kHz   8kHz
 0.00         2.61   2.41   2.50   2.03   1.62
 1.00         2.07   2.13   2.05   1.74   1.33
```

That is the mean-versus-measured gap read along the scatter axis: mixing narrows a spread the allpasses opened, so it shows up as scatter shortening the fit. Both figures survived the two checks that would have made them artefacts: the fall is present in every octave band and not only broadband (ADR-0023), and the fits are good throughout, r-squared 0.993 to 0.999, so it is not a sparse tail defeating the fit at the unmixed end.

## What input focus does, measured

Ping-pong is a ring: energy walks line 1 to 2 to N and back to 1. On its own that is not enough for a rotating multi-tap delay, because an input entering every line at once sounds all N line delays together and buries the circulating pattern among them. Input Focus is the control over where the signal enters. Measured on 4 lines at 23.1 / 40.8 / 72.0 / 127.3 ms with diffusion off (`--bin topology`):

```text
  Input Focus 0 (uniform)        Input Focus 1 (one line)
    23.3 ms   0.830  <- ring       23.3 ms   1.000  <- ring
    41.0 ms   0.613                64.1 ms   0.634  <- ring
    64.1 ms   0.526  <- ring      136.1 ms   0.707  <- ring
    72.2 ms   0.829               263.4 ms   0.654  <- ring
   113.0 ms   0.683               286.6 ms   0.367  <- lap 2
   127.4 ms   1.000               327.4 ms   0.232  <- lap 2
   136.1 ms   0.586  <- ring      399.4 ms   0.259  <- lap 2
```

At full focus only the cumulative sums survive, 23.3, 64.1, 136.1 and 263.4 ms, each at its own pan position, and the whole pattern repeats once per 263.4 ms lap. The sums are of loop lengths rather than of the bare line delays: a hop costs the line's delay and its diffuser chain, and the chain is travelled even at zero diffusion (`../primitives/allpass/README.md`), worth a fraction of a millisecond a hop and nothing at all in the amplitudes.

The control is continuous rather than a mode, and it is safe to sweep for the same reason per-line pan is: the input vector is applied once per sample on the way in, never inside the feedback loop, so it cannot move the decay time or threaten stability. A test asserts the decay rate holds across the sweep, and the gains are bit-exact 1.0 at zero. Injected energy is held constant, so the control changes where the signal enters and not how loud the result is. Density does not drive it, because where the signal enters is a routing choice and not a point on the delay-to-cloud journey.

## A chorus is this network at chorus lengths

A multi-voice chorus is the central claim pointed at the modulation family: a network whose matrix is near identity, whose lines are at chorus lengths and whose modulation is up *is* a bank of detuned voices summed. R73 asked whether the continuum already reaches it without a second structure. It does, and `--bin chorus` is what says so:

```text
  setting                              n   first   last   spread      far    T60
  Chorus preset (the stereo delay)     1    19.5   19.5     12.5     0.0%   0.01
  Symphonic preset (the network)      14     7.6   37.5     10.5     0.0%      -
  network: size 0.25, density 0.15, depth 1.5  17     7.6   50.6     19.5     0.2%   0.19
  network: size 0.25, density 0.15, no sweep  16     6.1   50.3      1.0     0.0%   0.18
  network: a small room (size 1.0, 0.8)  61    30.7   59.8      1.0     0.0%   1.34
```

`n` is how many arrivals land in the first 60 ms, spread is the half-width in cents holding 80 % of the energy around a 440 Hz carrier, and T60 is at 500 Hz, a dash meaning the decay is not a straight line, which is what "no tail" looks like. The Symphonic preset is that point: fourteen arrivals between 8 and 38 ms, the same detune the Chorus preset gets from one voice a side, and nothing left behind them. Grow the size and the density and the same machine is a room.

Tri-Stereo places those voices across the field instead of at its edges, which is a topology rather than a feature. Width deals the lines in mirrored pairs, so a wide chorus has its voices to either side with nothing placed on its own; four rings at full separation give each group its own place, and the lines inside a group are the voices there. The first four arrivals land at +1.00, +0.50, -0.50 and -1.00, which no setting of Width produces. `--bin chorus` prints the field voice by voice.
