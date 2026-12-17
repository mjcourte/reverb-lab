# fdn

The feedback delay network, and the matrix that stirs it. `network` is the loop — input
diffusers, per-line delay, allpass chain, damping, gain, mixing matrix, per-line pan.
`mixer` exists for `network` alone and holds the feedback matrix `A`.

Everything below is a decision about this folder. Project-wide records it leans on stay in
`docs/adr/`: ADR-0012 on measuring with more than one method, ADR-0018 on tests owning their
tables, ADR-0023 on quoting decay per band, and ADR-0028 on delay and reverb being one
structure, which is what scatter is the axis of.

## Decisions

### Expose the input and output vectors, never the feedback matrix

An FDN has three pieces of routing — the input vector `b`, the feedback matrix `A`, and the
output vector `c` — and a plugin has to decide which a user may touch. Expose `b` and `c`
freely; never expose `A` element-wise.

The asymmetry is not taste. `b` and `c` are applied once, so any values at all are stable:
they change level and imaging and nothing else. `A` is applied on every pass, so after *k*
passes the signal has been multiplied by `A^k` and its eigenvalues raised to the *k*-th
power. Any eigenvalue above unity diverges; any below adds decay nobody asked for. A single
editable cell is enough to do either.

The vocabulary follows the decision. `A` is a type, `Mixer`, with a `Topology` enum naming
its settings; `b` and `c` are per-line gain arrays inside `Fdn`, assembled in the `process`
loop and owned by nothing. **"Topology" in this project means `A` and nothing else** — a
reader tracing the network will find three distributors and only one of them under that
name. Per-line pan lives in `c` and is therefore unconstrained, continuous and unlimited:
it is a readout, not part of the loop, and panning a line cannot affect its decay or the
network's stability. A per-line feedback row is `A`, so it is not offered; what the user
gets instead is the scatter axis, which is constrained to stay orthogonal.

`every_line_count_and_scatter_is_orthogonal` checks `A A^T` against the identity at every
line count and scatter setting. Freeze relies on it: held energy neither grows nor dies only
because `A` is orthogonal at every setting, not just at the corners.

**`b` and `c` are unconstrained, not independent.** The per-sample argument above is sound,
and it is not what went wrong. What it does not say is that `b` and `c` are derived from
shared state, and that some of that state belongs to `A`:

* Per-line pan is `c`, and `b` reads the same pan values. Input stereo placement is
  `placed_i = mid - side * pan_i`, so where a line sits in the output image also decides
  what it is given — `b` is an n×2 matrix, not a column.
* Input focus feeds one line per ring, so the shape of `b` depends on `A`'s group count.
  Pan assignment and the input vector are therefore both recomputed whenever the topology
  changes, not only when their own controls move.

So `A`'s structure propagates into `b` and `c` even though both sit outside the loop. The
failure this permits is not instability — that half holds — it is a routing that starves or
cancels. With the rings collapsed onto opposite sides and the input placed by pan, the one
focused line sat where its own placement term cancelled it, and the documented dual-mono
setting emitted nothing at all. Freedom in `b` and `c` is freedom from the *stability*
analysis, not freedom from analysis: they still need a test that signal comes out, because
nothing in the orthogonality argument covers them.

`focus_feeds_one_line_per_ring_and_keeps_the_energy` pins the shape of `b` against the group
count, and has to set focus *before* the topology — the other ordering recomputes the vector
anyway and cannot see a stale one. `full_separation_collapses_each_ring_onto_one_pan` is the
cautionary one: it checks that the pans land where dual mono needs them, they always did,
and it passed for as long as the feature emitted silence.
`a_dual_mono_tail_passes_one_side_through_its_own_ring` is the test that asserts audio.

### Generate a dense matrix, and apply it as a dense product

`A` is built as a dense `n x n` matrix when a parameter changes, and applied as a dense
matrix-vector product once per sample.

The classical cheap choice is a butterfly network computing a Hadamard mix in `n log n`
adds. Two objections. It covers only power-of-two counts, and `Mixer::new` takes any count
up to `MAX_LINES` — 6, 10, 12 and 14 are tested, even though the plugin offers only powers
of two (ADR-0015). The deciding objection is that a butterfly gives one fixed mix, and
scatter needs a continuous path from the identity to a uniform one. A fixed structure cannot
be a knob.

The cost is `n^2` multiply-adds per sample instead of `n log n`, 256 against 64 at 16 lines,
which `--bin matvec` measures at 11 % of the network. Affordable, but not free, and it did
not vectorise by itself: see the dispatch decision below, which corrects an earlier claim
here that a dense matvec "vectorises perfectly".

### Interpolate along a geodesic, using a matrix exponential

Scatter has to move continuously from the identity to a well-mixed matrix while staying
orthogonal the whole way, or the stability guarantee above fails somewhere in the middle.
For skew-symmetric `K`, use `exp(sK)`, followed by a Gram-Schmidt pass. `exp(sK)` is
orthogonal for every `s`, equals the identity at `s = 0`, keeps determinant +1 throughout,
and passes no singularity; Gram-Schmidt afterwards makes orthogonality exact regardless of
where the series is truncated.

Three simpler constructions were built and measured first. **Their figures cannot be
reproduced — the code is gone — so they are recorded here or lost.**

* **All pairs rotated by one shared angle.** Mixes badly. Lexicographic order puts line 0
  through `n-1` consecutive rotations before line 1 is touched, so early lines dominate: at
  8 lines the strongest path carried 57x the weakest.
* **All pairs rotated by fixed pseudo-random angles.** Better, still not uniform. One sweep
  cannot reach a uniform orthogonal matrix however the angles are chosen, because the last
  rotations applied dominate the result. Measured 21x at 4 lines, with one entry at 0.94 —
  nearly a permutation rather than a mix.
* **Gram-Schmidt of `(1-s)I + sT`** toward a uniform target `T`. Fragile: singular near
  `s = 0.5` whenever `T` has an eigenvalue near −1, which a uniformly distributed `T`
  generally does.

A fourth was measured rather than lost, and is under "Fan-out is a within-family measure"
below: **a sparse generator**, coupling each line to only a few others. It mixes better by
fan-out and worse in the tail, and saves nothing, because `exp(sK)` is dense however sparse
`K` is.

Determinant +1 throughout is what forces the negacyclic shift, next: a plain even cycle has
determinant −1 and so lies in the other component of `O(n)`, which no continuous path from
the identity reaches. `--bin topology` computes the reachability table.

### Make ring routing continuous, using a negacyclic shift

A ping-pong is a cyclic permutation of the lines, and the plain cycle over an even line
count has determinant `(-1)^(m-1)` = −1, so it sits outside `SO(m)`. The obstruction is
topological, not a failure to find a cleverer interpolation: **no continuous
energy-preserving path to it from the identity exists.**

So use the negacyclic shift — the last line returns to the first with inverted polarity —
for even ring lengths, and the plain cycle for odd ones. Its determinant is +1 for even `m`
and its eigenvalues are the `m`-th roots of −1, none of which is −1 itself, so every
eigenvalue sits in a conjugate pair and a real fractional power exists.

The alternatives were a ring as a separate mode, which is what `Topology::PingPong` still is
and which would make ring amount a switch rather than a control, or accepting the plain even
cycle and giving up continuity. The trade is explicit: the plain even cycle *or* a
continuous control, not both.

Full ring amount inverts polarity once per lap at even ring lengths. That is a real change of
sound, not a rounding artefact, and it is audible at two lines — where it happens to help,
breaking the period-two symmetry that makes short rings ring. At sixteen lines damping and
diffusion have smeared the signal long before the lap completes.

Narrower than it first looks: a shift-by-`k` permutation has `gcd(k, n)` disjoint cycles and
determinant `(-1)^(n - gcd(k, n))`, so half are continuously reachable — on 16 lines, shifts
by 2, 4, 6, 8, 10, 12 and 14. Negating one row of the single-cycle ring also gives +1. An
earlier version of this reasoning overstated the obstruction as covering all of them.
`--bin topology` has the computed table; the derivation of the fractional power is in
`cycle_power`'s doc comment, which is an equation and stays there.

### The rotation angle that mixes best depends on the line count

`BEST_ANGLE` is a measured angle per line count, so that `scatter = 1` is the best mixing
that line count can do.

It was `FRAC_PI_2` for every count, and the comment beside it said it had been "tuned for
mixing uniformity by `scatter_is_well_mixed_at_full`". No test of that name existed anywhere
in the tree. A rotation of `pi/2` in a plane is not a mix: it is a signed permutation,
carrying energy from one line to another instead of spreading it across them. At four lines
the matrix at full scatter had one entry of 0.952 per row and the rest near zero. Measured as
mean effective fan-out — `1/sum(a^4)` on a unit-norm row, which reads 1 for a permutation and
`n` for all-to-all — mixing peaked partway along the control and fell back towards unmixed:

```text
 4 lines    scatter   0.0   0.2   0.4   0.6   0.8   1.0
            fan-out  1.00  1.22  2.04  2.70  1.76  1.21
```

So turning scatter up past about two thirds made the network mix *less*, worst where there
were fewest lines to mix. Fan-out now rises with the control and is maximal at full scatter
for every count from 2 to 16.

The angle is tabled rather than derived: the optimum moves with the line count in a way the
`sqrt(n-1)` normalisation does not capture, from `0.285 pi` at 4 lines to `0.387 pi` at 16,
and it is specific to `GENERATOR_SEED`. The table is owned by testing the property, not the
figures. `mixing_rises_to_a_maximum_at_full_scatter` asserts that fan-out never falls as
scatter rises and that nothing beats full scatter, which no entry can be moved without
breaking. `two_lines_mix_as_well_as_two_lines_can` anchors it against an analytic answer:
one plane has a known best, 45 degrees, where both entries are `1/sqrt(2)` and fan-out is
exactly 2. It read 1.000 before, the rotation having become a swap.

The gain is largest where the old behaviour was worst: fan-out at full scatter doubles at 2
lines and goes 1.21 to 2.73 at 4. Changing `GENERATOR_SEED` now invalidates the table, and
the tests fail rather than the mixing quietly degrading.

**Echo density does not follow it all the way at small line counts.** The two objectives
agree to within 2 % at 8 and 16 lines and part company below that: at 4 lines echo density
peaks near 0.70 and reads 0.31 at full, against a 0.44 peak. That is much better than the
0.09 it read before, and at four lines nothing makes a tail diffuse anyway. Fan-out is the
basis because it is a property of the matrix, the thing scatter controls — exact, cheap to
re-derive in a test, and independent of size, damping, diffusion and sample rate, none of
which echo density is. The landmark regions barely move, because the density spine brings
diffusion with it and a diffused tail is already mixed: of the nine, only Chamber's mixing
time changes at all, 78 to 72 ms, and all nine remain measurably distinct. The audible change
is concentrated where diffusion is low — the delay end of the continuum, and any setup whose
line count has been capped by hand.

### Sixteen lines is the ceiling, and density comes from diffusion

`MAX_LINES` is 16, storage is always allocated for that many, and there is no mechanism for
more. Eight is the usual minimum for a convincing tail and sixteen is where most commercial
FDNs sit. Past sixteen the returns fall off faster than the cost, and memory is not what
stops it — sixteen lines of 100 ms at 48 kHz is about 300 KB.

What stops it is two things. More lines make the delay-length distribution harder to tune,
since every length has to stay distinct and mutually prime. And very long decays need
*longer* lines rather than *more* of them to satisfy Jot's mode-density bound, which is a
statement about total delay (`util::min_total_delay_secs`), not about line count.

**So if sixteen lines sound thin, the fix is nested allpass diffusion inside each line, not
thirty-two lines.** A bare 16-line FDN sounds grainy and slightly metallic; a Dattorro plate
sounds lush with four lines, and the difference is the allpasses. Per-line diffusion buys
more perceived density per CPU cycle than line count does — which is what sets
`DIFFUSERS_PER_LINE`, next.

Raising the ceiling to 32 was rejected on the above, and the rings measurement later made the
case stronger than the argument was: at sixteen lines, echo density is flat to within noise at
every ring count, and sixteen groups of one line — sixteen parallel combs with no inter-line
mixing whatsoever — measures the same density as one fully mixed ring of sixteen. Density is
made by the per-line allpasses, not by how many lines exchange energy, so buying density with
line count is buying the wrong thing. L/R correlation is the thing that actually moves with
ring count.

With ADR-0015's restriction to powers of two the reachable counts are 1, 2, 4, 8 and 16,
which is what the const-generic instantiations below cover. The ceiling is a CPU budget
rather than a sound control: `Lines (Max)` caps what the density macro may use, and the macro
still makes its whole journey within whatever cap is set
(`../controls/README.md`).

### Four allpasses per delay line, not two

Each line carried two Schroeder allpasses on no stated reasoning. The literature suggests
four to eight for the input chain, so the question was whether the per-line chain gained
anything from more. The answer is four, as `DIFFUSERS_PER_LINE`, a compile-time constant.

**Two, the status quo,** is measurably worse, and the clearest figure is a failure rather
than a ratio: at density 0.5 on eight lines, one and two diffusers **never reach the mixing
threshold at all**. **A runtime knob** was rejected: sweeping the count means rebuilding,
which is deliberate, because a runtime control is a design decision the measurement did not
ask for and it would multiply the state every line carries for a parameter nobody sets twice.

```text
  count   mixing time, 16 lines, full density   density at 50 ms
      1                                155 ms              0.637
      2                                150 ms              0.765
      3                                 95 ms              0.919
      4                                 55 ms              0.962
```

**The methodology matters more than the numbers.** Mixing time is a threshold crossing, so it
jumps about and 155 against 150 is noise. Echo density at a fixed time is monotonic. The
decision rests on the density column; the mixing-time column is shown because omitting it
would hide that it disagrees. `--bin diffusers` is the measurement.

It costs 242 to 341 ns a sample, which is 1.21 % of a core becoming 1.64 %. It also moved
T60, which is a real cost and was not hidden: measured decay drifted from 1.68-1.79 s to
1.64-1.74 s against a 2.0 s request. Allpasses sit in the feedback loop, so adding them
lengthens the loop the decay gain is calibrated against — the mean-versus-measured gap above,
slightly worsened. The clean end is unaffected: density 0.0 to 0.2 still never mixes, which
is what it is for.

### Modulate the matrix for movement without pitch movement

A static tail is heard as ringing even when it is spectrally smooth, so it needs movement.
The usual source of movement is modulating the delay lengths, which resamples — and in a
feedback loop every pass resamples again. Matrix modulation sweeps the mixer's rotation axis
instead. Because the matrix is orthogonal at every setting, rotating the state vector moves
the sound while resampling nothing.

**Delay modulation alone** compounds badly for pitch. Measured on a settled tone, 0.5 ms of
depth produced **59.7 cents** of spread across a three-second tail against the 3.8 cents a
single pass predicts — fifteen times over. The modulation default was cut to 0.15 ms as a
result. **Diffusion, to smooth the tail instead,** was never the lever: the late tail is
already as diffuse as ideal noise, 29.9 % late-band peakiness against 29.6 % for an ideally
diffuse reference. The problem is temporal, which no spectral measure sees, so it needs
movement and not more smearing.

Matrix modulation costs 0.082 cents of pitch spread per per cent of envelope movement against
delay modulation's 2.28 — about 28 times less — and holds energy to +0.08 dB at full depth
across all three topologies. That energy figure is the real losslessness test; the steady-tone
level and the fitted T60 both move for reasons that are not leaks.

It also corrected an overclaim. Delay-modulation compounding had been written off as "simply
wrong" on the strength of a throb measurement. It is wrong for the envelope and right for
pitch, which is a different statement and the one the figures support. `--bin matrixmod` is
the measurement.

**A crash came out of it.** Centring a symmetric swing of `depth` inside a 0..=1 axis needs
`clamp(depth, 1 - depth)`, whose bounds invert above 0.5 and panicked the audio thread at
full depth. Half the axis is the most a symmetric swing can use, and the control maps its full
travel onto that.

### The decay gain calibrates the mean of a loop's decay rates, not the one you measure

A line's per-pass gain is solved from its own loop length, `g = 10^(-3L/(T60 fs))`, with `L`
the delay plus the diffuser delays, so that a line asked for 2 s decays in 2 s. Measured, it
does not: at full scatter a 2 s request read 2.07 s at 500 Hz, and at the identity 2.41 s,
around 20 % long, in every octave band, with r-squared between 0.993 and 0.999. Neither
standard explanation applied — the fall was not broadband-only, so not ADR-0023's bend, and
the fit was straight, so not a sparse tail defeating the least-squares.

**Calibrate the mean, state that it is the mean, and add no compensation.**

A line is a delay of `L` samples, a chain of Schroeder allpasses of delays `m_i` all at
coefficient `g`, and the gain `gf`. Its poles are the zeros of

```text
    P(z) = z^L * prod_i (z^m_i - g)  -  gf * prod_i (1 - g z^m_i)
```

which is monic of degree `L + sum(m_i)` with `P(0) = -gf`. The product of the root magnitudes
is therefore `gf` *exactly*, whatever `g` is and however many allpasses there are, so the
geometric mean pole radius is `gf^(1/loop)` — which is what `feedback_gain` solves for. The
loop-length correction is exact, and exact on the mean alone.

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
measures long — **at one line, with no matrix at all**, which is the observation that settles
the attribution. The matrix's role is the opposite of the one it was given: coupling the lines
lets energy leave a line where a mode is slow for one where it is fast, which narrows the
spread, so opening scatter makes the measurement *better* and looks from the outside like
scatter setting the decay. The spread is scale-invariant — the same figures to about a per
cent at twice and four times the delay lengths — so it is set by the coefficient and the
chain's fractions, and no choice of `size` or delay length escapes it.

Three compensations were rejected.

**Scale the per-pass gain down until the fit reads right.**
`the_decay_gain_carries_no_diffusion_compensation` now fails if anyone tries it. It trades a
mean that is right for a fit that is right: the loop's modes span 1.41 s to 4.87 s about a
2.0 s mean at the shipped maximum coefficient, and pulling the mean down to centre the *late*
decay on the request makes the *early* decay too fast. There is no single factor that makes
both right, because the thing being compensated is a spread and the compensation is a scalar.

**Calibrate on a T30 fit instead.** The same reason in a slower form: it makes "Decay" mean
"what a -5 to -35 dB least-squares will report", which is a property of the measurement window
and not of the reverb. Table 3 of `decayspread` is the refutation — at coefficient 0.65 the
same band fits 2.14, 2.38, 2.67, 2.91 and 3.07 s over five successive 10 dB windows, so there
is no window-independent number to calibrate against.

**Cap the coefficient lower.** Unnecessary, and it would cost the density the allpasses are
there to buy. The spine already keeps it at or under 0.65 and, more to the point, never pairs
it with a low scatter.

**The user-visible half of the fault does not exist.** Measured along the shipped density
spine, every octave band lands within +6.4 % and -3.5 % of the request at every density, with
no trend in density. The 20 % came from holding diffusion at the spine's maximum while
sweeping scatter to zero, and the spine cannot produce that pair: scatter finishes its ramp at
density 0.70 while diffusion does not reach its maximum until 1.0, so by the time the
coefficient is deep the matrix is already fully open.
`scatter_leads_diffusion_all_the_way_along` has asserted that ordering since the density spine
was designed, for reasons that had nothing to do with decay, and it turns out to be what keeps
this safe. The guard is load-bearing for a second reason now, so weakening it on the first set
of reasons would reopen a fault in a different control.

**"T60" is a mean, and the tail is longer than it.** This is a property of allpass diffusion,
not of this implementation, and it is arguably the right behaviour — a room's modes do not
share a decay rate either. But the figure in the manual is the mean, and anyone comparing this
against a reverb whose tail is not diffused will hear ours as the longer one at the same
setting.

`--bin decayspread` has five tables: the isolated line (the cause), the scatter-by-diffusion
grid (the exoneration), the fit-window sweep (no single rate), the spine (no user-visible
fault), and the pole radii with the scale-invariance check (the mechanism).

### Dispatch the matrix-vector product to const-generic code

`Mixer::apply` is a dense `y = A x` over up to 16 lines, evaluated once per sample — 256
multiply-adds at full width. The hand-rolled product stays, but dispatches once per sample on
the line count to a `const`-generic body so both loop bounds are compile-time constants.

**`glam`** was the proposal, on the reasoning that a well-optimised library would be faster and
certainly less code. It cannot express the problem: it stops at `Mat4` and this is up to 16x16,
so it could only be a 4x4 block decomposition — more code, which was the argument against the
status quo. **A fixed 16x16 loop, zero-padded,** wins at 16 lines and loses badly below,
because four lines then pay for 256 multiply-adds instead of 16; measured 3x slower at four
lines. **Four-wide manual chunking** was no better than the const-generic form and harder to
read.

**Fixing only the row bound** changed nothing measurable — 70.29 ns against 70.44. This is the
finding that mattered: the *inner* bound was the whole obstruction, because a runtime trip
count stops LLVM unrolling and vectorising the inner product. The cost was never the
arithmetic.

Faster at every line count — roughly 2.8x at four lines, 1.9x at eight, 1.8x at sixteen — with
no new dependency. Five instantiations cover every reachable count because line counts are
powers of two (ADR-0015); the fallback arm is unreachable and deliberately slow rather than
wrong. **The shape is load-bearing and fragile to tidying**: folding the match back into one
loop over `self.n` silently restores the original cost. `--bin matvec` keeps every variant,
including the losers, and re-measures on demand.

### SIMD across delay lines is deferred

A block-processed SIMD FDN was proposed, quoting roughly 231 ns per sample at 16 lines and
naming "the block-transpose pattern" as the route. Both the framing and the figure needed
checking before any work started. The answer is: not yet, and here is why.

**A block transpose** does not apply. That pattern vectorises across *time*, and an FDN is a
feedback network: sample *k+1* does not exist until sample *k* has been mixed and written
back. The parallelism an FDN has is across *lines*.

**Assuming it is memory-bound** is false, which is the reason this is a deferral rather than a
rejection. Scaling every delay by 8x — the same arithmetic over eight times the memory — costs
about a tenth more time. Every read and write head advances one sample per sample, so these
are sixteen *linear* streams, the pattern hardware prefetchers are built for. Footprint is
nearly irrelevant; access order is what matters.

What remains is dependency-chain latency: a delay read, a damping pole, a shelf and four
allpasses in series, each waiting on the one before. Four lanes carrying four independent
lines is the right answer to that, so the idea is sound — better motivated than when it was
proposed, not worse.

The cost is the obstacle. It needs the per-line state turned inside out, one array per filter
over lines rather than one filter per line, and the delay buffers interleaved so a lane's
samples are contiguous. `wide` is the crate for it: portable `f32x4`/`f32x8` on stable,
`no_std` by default. That is a deep change to `DelayLine` and the network's core loop, for
about 1.5 % of a core becoming perhaps 1 %. Revisit if the plugin is ever run at many
instances, or if line counts above 16 are wanted.

`--bin matvec`'s appendix measures the breakdown: the matrix is 11 % of the network, the fit is
about 29 ns fixed plus 16 ns a line, and the size sweep is what shows it is not memory-bound.
It supersedes the original 231 ns figure, which predates four diffusers per line.

## What scatter does, measured

Normalised echo density over the three windows, mixing time, and decay per octave band. 16
lines, 48 kHz, size 1.0, damping 9 kHz, a 2.0 s request, modulation off. Regenerate with
`--density-sweep` for the spine's own path, or by sweeping `set_scatter` directly with the
rest of the structure held still.

**It is the delay-to-reverb axis, and that is its whole job.** With the diffusers off,
scatter alone carries the tail from a row of taps to noise:

```text
 scatter    0.00   0.20   0.30   0.50   0.70   1.00
 NED late   0.18   0.30   0.63   0.90   0.95   0.97
 mix time      -      -  528ms  468ms  398ms  412ms
```

Below about 0.2 there is no mixing time to measure: the tail never becomes diffuse. From 0.7
up the mixing time is flat, to the resolution of the measurement.

With the spine's diffusion, every band shortens as scatter rises, by 12 % to 21 %:

```text
 scatter     125Hz  500Hz  1kHz   4kHz   8kHz
 0.00         2.61   2.41   2.50   2.03   1.62
 1.00         2.07   2.13   2.05   1.74   1.33
```

That is the mean-versus-measured gap above, read along the scatter axis: mixing narrows a
spread the allpasses opened, so it shows up as scatter shortening the fit. Both figures
survived the two checks that would have made them artefacts — the fall is present in every
octave band and not only broadband (ADR-0023), and the fits are good throughout, r-squared
0.993 to 0.999, so it is not a sparse tail defeating the fit at the unmixed end.

## Retracted

### Fan-out is a within-family measure

Two variations on the scatter generator were asked for — random cross-feed, and a variable
number of cross-feeds instead of one dense coupling. Both are null, and the way they are null
is worth more than either variation would have been.

The generator is `exp(s*theta(n)*K/sqrt(n-1))` for one fixed skew `K` of unit entries with
pseudo-random signs, so three things are free: the angle, the seed the signs come from, and
which pairs `K` couples at all. The angle has nothing left in it: searched on a 0.002 grid to
2.4 radians, the fan-out optimum lands on `BEST_ANGLE` to within 0.0 % at every line count,
which is the first independent confirmation of that table since it was measured.

**The seed is a genuine degree of freedom by the matrix metric.** Ranked over 1500 seeds on
the worst fan-out share across 4, 8 and 16 lines, `GENERATOR_SEED` comes 1174th. Several seeds
read 9.2 to 9.25 at 16 lines against the shipped 7.67 — 48 % of the `n` ceiling going to 58 %
— at the existing table angles, with no reversal along the sweep, so
`mixing_rises_to_a_maximum_at_full_scatter` would still pass on a straight seed swap. Then the
impulse responses, diffusion off so the matrix is the only thing mixing, echo density averaged
over seven mode layouts as ADR-0012 requires:

```text
 NED 300-800 ms, 16 lines, scatter 1.0     mean    layout spread
 0x5EED1234, fan-out 7.67 (shipping)       0.947       0.207
 0xD35D3DE0, fan-out 9.25                  0.958       0.150
```

Eleven thousandths, against a spread of two hundred. At four lines the better-mixing seeds
measure slightly *worse*, 0.373 against 0.400. Twenty per cent more mixing by the objective
the angle table was tuned against buys about one per cent of the quantity that separates a
delay from a reverb, well inside the noise of which delay lengths you happened to pick.

**Fewer cross-feeds mixes better and sounds worse, which is the finding.** A ring-coupled
generator — two cross-feeds per line, line `i` feeding `i+1` only, so the matrix comes out
circulant — reaches fan-out 3.999 at four lines against 2.729, an exact Hadamard, and 6.000
against 4.378 at eight, monotone along the sweep in both cases. The tail disagrees flatly:

```text
 NED 300-800 ms, scatter 1.0, seven layouts    8 lines   16 lines
 dense, as shipped                              0.805      0.947
 ring-coupled, +37 % and -18 % fan-out          0.669      0.898
```

Consistent in direction at both counts and at both scatter settings, and at eight lines the
mixing time stops being measurable at all. The mechanism is visible in the matrix: a circulant
spreads every row widely and gives every line the *same* spreading pattern, one shift along,
so the arrivals keep landing on top of each other and the tail stays periodic however wide
each row is.

So the lesson is about the objective rather than about either variant. **Fan-out is a
within-family measure.** The angle table used it correctly — one generator, one angle varying,
a property of the matrix that the control actually moves — and it stops tracking anything
audible the moment the family changes. Three figures here are higher than the shipped ones on
fan-out and lower on echo density, which is as clean a demonstration as the project is likely
to get that a cheap matrix statistic is not a stand-in for the capture. Anything compared
across *structures* rather than across settings has to be compared on echo density.

Two smaller results, recorded so nobody re-runs them. Gaussian magnitudes instead of unit signs
are worse, mean peak fan-out 6.76 against 8.03 at 16 lines over 400 seeds, which confirms the
reason already written beside the draw in `Mixer::new`. And sparsity buys no CPU whatever it
does to the sound: `exp(sK)` is dense however sparse `K` is, so a cross-feed count is a
character control and never a performance one — it would need its own measured angle table per
count, for a character difference the capture says is a loss.

The four-line corner is not a matrix problem either. Echo density there peaks near 0.48 at
scatter 0.70 and falls above it under every generator tried, including the one that reaches a
Hadamard. Four delay lines cannot make a diffuse tail, so the reversal is a property of the
line count rather than of the mixing.

### One window is a hypothesis too

The decay investigation above swept one control and attributed the effect to it, at a setting
of a second control that the shipped macro never produces together with the first. Both halves
of that are ordinary mistakes: holding a parameter at a value the product cannot reach, and
reading a correlation along the only axis you moved. The isolated-line reading cost one run and
would have redirected the whole ticket.

The cheapest reading was also the last one taken. Fitting the same 500 Hz band over successive
10 dB windows, coefficient 0 gives 2.042, 2.038, 2.043, 2.047 and 2.044 s — one rate, read five
times. Coefficient 0.65 gives 2.14, 2.38, 2.67, 2.91 and 3.07 s, climbing toward the slowest
pole's own 4.87 s and never arriving. A single r-squared of 0.998 over one window says the
curve is locally straight; it says nothing about whether the thing has one decay rate.
ADR-0012's rule is "one method is a hypothesis". **One *window* is a hypothesis too.**

### Teeth are not periods, so two lines cannot be a plate

A Dattorro figure-eight was wanted beside `Fdn` as a sibling — the same blocks, a different
structure. Measuring the baseline first said otherwise.

The baseline is `--bin plate`: two delay lines cross-coupled by the ring, heavy in-loop
diffusion, which is the figure-eight's shape expressed in this structure. It reads 0.024 over
30-100 ms against 0.493 at four lines and 0.532 at sixteen, while reaching 0.931 over
300-800 ms against sixteen lines' 0.993. As dense as sixteen lines late, and empty early.

The reason looked structural and turned out to be arithmetic. Dattorro's tank differs from
this network in exactly one way: he reads the loop from inside it, seven times a channel,
where this reads each line once at its end. Everything else is already here — the two
cross-coupled tanks are the ring at two lines, the in-loop allpasses are `DIFFUSERS_PER_LINE`,
the input chain is `INPUT_DIFFUSERS` — and the arrangement *within* a line cannot matter,
because the loop is linear and time-invariant, so a cascade commutes and only the pickup
points can tell two orderings apart.

So `set_interior_taps` was built, and it half worked. At two lines the early window goes 0.024
to 0.226, a ninefold rise, and every layout gets a measurable mixing time instead of six of
seven. But four lines without any taps still read 0.493. **Three experiments then failed to
close the rest of the gap, and together they explain it.**

*More taps.* Three give 0.164, six 0.226, ten 0.245. Each adds less than the one before, and
the curve heads for about a quarter, not towards a half.

*Pickups between the diffusers.* Dattorro reads between his allpasses, so the obvious next
move was to sum the running value after each in-loop diffuser — free, no extra reads, and
differently smeared at each pickup. It did nothing: 0.025 against 0.024. Obvious in hindsight,
and worth writing down for that reason. The diffusers sit *after* the delay, so every pickup
in that chain has already paid the whole line delay; they are differently smeared copies of
the same late arrival, not earlier ones.

*Input diffusion.* The other candidate was the input chain, where a plate's early smear is
usually credited. Swept from zero to the full length of the chain it moves the early window at
four lines, 0.376 to 0.493, and **not at all** at two, 0.027 to 0.024. That asymmetry settles
it: the input chain smears what arrives, and at two lines almost nothing arrives in that window
to smear.

**A recirculating line has one period however many places it is read.** Reading it at seven
positions gives seven teeth on one comb, repeating in the same pattern lap after lap. Four
independent lines give four incommensurate periods whose superposition is aperiodic, which is
what echo density measures. Teeth are not periods, extra teeth saturate, and from four lines up
they actively cost: loud correlated copies make an already aperiodic early field bursty, which
is why four lines with taps reads 0.268 against 0.493 without them.

**A figure-eight has two loops, so it is subject to exactly this limit.** Whatever a Dattorro
plate is worth copying for — the stereo pattern its taps make, the particular colour of two long
tanks — it is not an early field that two periods cannot produce. Anyone proposing the sibling
network has a number to beat and the reason it will be hard to beat.

What survives is worth having and is not what it was built for. The taps improve the mid
window, the late window and the mixing time at *every* line count: at sixteen lines the mixing
time drops a third, 244 ms to 163 ms, with the early window unchanged. A control added to rescue
two lines earns its place at sixteen. Two cautions for whoever uses it: the cost is 2.0x the
network at two lines and 3.4x at eight — six cubic reads a line, scattered through a buffer far
larger than the cache, so the figure is misses rather than multiplies — and the normalisation
treats the taps as incoherent with the line ends, which they are not quite, so the whole
response rises 0.7 to 2.4 dB rather than staying put. Both are measured by `plate`.

### A tri-chorus wants a line count that is not a power of two, and cannot have one

Declined, and recorded because the obvious improvement is very obvious and somebody will reach
for it again.

**The arithmetic decides the case on its own.** Line `i` of `n` is offset by `i/n` turns. A
120° relationship is `i/n = 1/3`, which needs `3 | n`. No power of two is divisible by three.
So it is not that the powers of two happen to miss 120° — 4 gives 0/90/180/270, 8 gives
multiples of 45, 16 gives multiples of 22.5 — it is that no power-of-two line count can ever
reach it. Proved rather than measured, which is the one kind of claim here that needs no
capture.

**What three lines would cost.** ADR-0015 is not a menu restriction; it is load-bearing in two
places. `DensitySpine::lines` *computes* the count by snapping to a power of two, and
`set_max_lines` floors the ceiling to one, so a `LineCount::Three` alone changes nothing and
both would have to give. Worse, `effective_groups(3, 2)` is **1** and `effective_groups(3, 4)`
is **3**, against a plugin offering 1, 2, 4 and 8 rings — so at three lines three of the four
ring settings would silently deliver something else. That is exactly the lying control the
power-of-two rule removed, and `a_ring_count_is_never_silently_reduced` is the test standing
over it. Admitting three lines means weakening that test to let a feature past it.

**For anyone who wants the sound rather than the number.** 120° is a property of three-voice
hardware, not a requirement of lushness: the musical goal is voices whose sweeps never align,
and four lines give four of them evenly spread at 90° with nothing to change. The hardware had
three voices because three BBD lines was what the budget bought. What moved instead is the
voice count, decoupled from the line count, so three sweeps can sit on four lines.

### The tail was never short of diffusion

Reports of a ringy reverb led to asking whether the per-line allpasses do enough. They do, and
the first attempt to find out measured nothing at all.

That attempt compared T60 in sixth-octave *steps* using an octave-*wide* filter, so adjacent
bands were almost the same signal and every setting returned 0.0 % roughness. **Resolution comes
from the filter's bandwidth, not from how finely the centre frequency is stepped.** Rebuilt with
Q = 30 bands, late-tail energy over 0.3 to 1.5 s, and the damping tilt divided out by a running
median, calibrated against exponentially decaying Gaussian noise:

```text
 ideal diffuse tail            spread 29.6 %   worst peak 199 %
 the network as shipped        spread 29.9 %   worst peak 232 %
```

Statistically indistinguishable from ideal, and sweeping line diffusion from 0.30 to 0.80 and
modulation from 0 to 1.5 ms moves it between 27 % and 41 % with no trend, which is a measure
sitting on its own noise floor. More allpassing cannot help.

What the measure cannot see is *time* variation, and that is where the fault was. Peak pitch
deviation is `2*pi*rate*depth`, so at the 0.7 Hz rate a 0.0375 ms cap gives 0.29 cents, which is
inaudible even in direct comparison, against 3.8 cents at 0.5 ms and 11.4 at 1.5 ms. The cap was
conservative by a factor of twenty on reasoning that did not survive arithmetic, and a static
tail is heard as ringing even when it is spectrally smooth. The depth and the rate are both
controls now, because the effect is temporal and no spectral measure can judge it.

### Half a fix measures like no fix at all

Once the quantised diffuser targets got their fractional delays, the per-line chain had not
improved by a single per cent: the input chain went from 14.21 % of output RMS to 2.23 %, line
diffusion sat at 25.88 % against 26.95 %. Same change, same mechanism, one chain fixed and one
untouched.

The difference is that the per-line diffusers are inside the feedback loop. `recompute_gains`
took the per-pass decay gain from `line.loop_length as usize`, and the loop length is fractional
precisely once the diffuser delays inside it are, so the delays stopped snapping and the *gain*
went on snapping, once per whole sample of loop length. The guard puts a number on it: the gain
held still across 1337 of 2000 steps of a diffusion sweep, then jumped.

**A quantisation that feeds a calibration is two quantisations, and fixing the one you can see
leaves a measurement that looks exactly like failure.** What stopped this becoming a rethink was
that the input chain *had* moved: one of two identical changes working is a much better clue than
neither working.

### Three wrong answers about one pan skew

Raising the ring count pushed the image right, and the first fix was for a state that cannot
happen. A test called `ring_pan` with a raw group count, found 8 lines in 3 rings leaving a mean
pan of +0.25, and fixed it, but `effective_groups` reduces 3 to 2 before anything sees it. Driven
through the real path the mean pan was already zero.

**The mean was the wrong statistic anyway.** It is zero for any sensible pattern. What matters is
the running sum as the walk proceeds, because the walk decays and whatever it visits first is
loudest. Rendering the impulse response and measuring stereo energy found +0.498 right-heavy with
input focus at once, from one character: `cos(0) = +1` puts every ring's first member hard right,
which is exactly where the energy enters.

```text
 rings    cosine    sine    star polygon    sine + per-ring rotation
     1    +0.405   +0.234         +0.274                      +0.064
     2    +0.305   +0.128         +0.305                      +0.128
     4    +0.224   +0.224         +0.224                      +0.224
```

Sine starts the circuit centred, which fixes where the input lands. The star polygon, stepping
around the circle by roughly half its size so consecutive stops alternate sides, was meant to fix
the sweep being lopsided under decay and made things *worse*, because it put position 0 back at
`cos(0)`. Rotating each ring by its own index is what fixed the single-ring case.

Four rings over eight lines is not fixable here. Two members a ring means two positions, opposite
each other; one of them holds line 0, and input focus sends everything to line 0. No pan pattern
avoids a skew built by concentrating all the input on one line of a two-position ring.
