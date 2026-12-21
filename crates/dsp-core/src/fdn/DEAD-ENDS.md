# fdn: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. Reaching for one again needs a reason the entry does not already answer. `README.md` is what is here and how it works.

## Scatter and the matrix

### Three simpler ways to interpolate from the identity

**The idea.** Reach a well-mixed orthogonal matrix without a matrix exponential.

**Why it is closed.** All three were built and measured. *One shared angle on all pairs:* lexicographic order puts line 0 through `n-1` consecutive rotations before line 1 is touched, so at 8 lines the strongest path carried 57x the weakest. *Fixed pseudo-random angles:* one sweep cannot reach a uniform orthogonal matrix however the angles are chosen, because the last rotations applied dominate, 21x at 4 lines, with one entry at 0.94. *Gram-Schmidt of `(1-s)I + sT`:* singular near `s = 0.5` whenever `T` has an eigenvalue near −1, which a uniformly distributed `T` generally does.

**Re-run it with** nothing; the implementations are gone, so these figures are recorded here or lost.

### A better generator seed, or fewer cross-feeds

**The idea.** The sign seed and the coupling pattern of `K` are free, so raise fan-out and the tail improves.

**Why it is closed.** Fan-out is a within-family measure: it tracks the control correctly within one generator and stops tracking anything audible the moment the family changes. `GENERATOR_SEED` ranks 1174th of 1500 on fan-out, and the better seeds buy nothing in the capture: 0.958 against 0.947 echo density at 16 lines, against a layout spread of 0.15 to 0.21, and slightly worse at four lines. Fewer cross-feeds mixes better by the statistic and worse in the tail: a ring-coupled generator reaches an exact Hadamard at four lines, and at eight reads 0.669 echo density against the shipped 0.805 with no measurable mixing time at all. A circulant gives every line the same spreading pattern, one shift along, so arrivals keep landing on top of each other and the tail stays periodic however wide each row is.

Two by-products. Gaussian magnitudes instead of unit signs are worse, 6.76 against 8.03 mean peak fan-out at 16 lines over 400 seeds. And sparsity buys no CPU, since `exp(sK)` is dense however sparse `K` is.

**The general lesson.** Anything compared across *structures* rather than across settings is compared on echo density, never on a matrix statistic.

**Re-run it with** `--bin topology`, `--bin matvec`.

### The four-line corner

**The idea.** Echo density at four lines peaks near scatter 0.70 and falls above it, so find the generator that fixes it.

**Why it is closed.** It falls above 0.70 under every generator tried, including the exact Hadamard. Four delay lines cannot make a diffuse tail; the reversal belongs to the line count, not the mixing.

**Re-run it with** `--bin topology`.

### Faster matrix-vector products that are not faster

**The idea.** Replace the hand-rolled dense product.

**Why it is closed.** `glam` stops at `Mat4` and this is up to 16x16, so it could only be a 4x4 block decomposition, which is more code than the status quo it would replace. A fixed 16x16 loop with zero padding measures 3x slower at four lines, which then pay for 256 multiply-adds instead of 16. Four-wide manual chunking is no faster than the const-generic form and harder to read.

**Re-run it with** `--bin matvec`, which keeps every variant including these.

### SIMD across the delay lines

**The idea.** Vectorise the network with `wide`, quoted at roughly 231 ns per sample at 16 lines.

**Why it is deferred.** The framing was wrong and the figure predates four diffusers per line. A block transpose vectorises across *time*, and sample `k+1` of a feedback network does not exist until sample `k` has been mixed and written back; the parallelism an FDN has is across lines. It is also not memory-bound: scaling every delay by 8x costs about a tenth more time, because sixteen read and write heads advancing one sample per sample are sixteen linear streams. What remains is dependency-chain latency, and four lanes carrying four independent lines is the right answer to it. The obstacle is cost: the per-line state turned inside out, one array per filter over lines, and the delay buffers interleaved, for about 1.5 % of a core becoming perhaps 1 %.

**Re-open if** the plugin is run at many instances, or line counts above 16 are wanted.

**Re-run it with** `--bin matvec`, whose appendix has the breakdown.

## Lines and structure

### Thirty-two delay lines

**The idea.** If sixteen lines sound thin, double them.

**Why it is closed.** Density is made by the per-line allpasses, not by how many lines exchange energy. Sixteen groups of one line, parallel combs with no inter-line mixing at all, measure the same echo density as one fully mixed ring of sixteen, and at sixteen lines density is flat to within noise at every ring count. The tuning cost is real too: every delay length has to stay distinct and mutually prime.

**Re-run it with** `--bin topology`, `--bin diffusers`.

### A Dattorro figure-eight beside `Fdn`

**The idea.** Build the plate as a sibling network: the same blocks, a different structure.

**Why it is closed.** A recirculating line has one period however many places it is read. Dattorro's tank differs from this network in exactly one way, reading the loop from inside it seven times a channel where this reads each line once at its end, and the arrangement *within* a line cannot matter, because the loop is linear and time-invariant, so a cascade commutes and only the pickup points tell two orderings apart. Reading a line at seven positions gives seven teeth on one comb, repeating lap after lap; four independent lines give four incommensurate periods whose superposition is aperiodic, which is what echo density measures. A figure-eight has two loops, so it is subject to exactly this limit.

`--bin plate` is the baseline: the figure-eight's shape expressed here reads 0.024 over 30-100 ms against four lines' 0.493, while reaching 0.931 over 300-800 ms against sixteen lines' 0.993. As dense as sixteen lines late, empty early. `set_interior_taps` raises the early window ninefold at two lines, to 0.226, and three further experiments stop there: more taps saturate (three 0.164, six 0.226, ten 0.245), pickups between the diffusers do nothing at all (0.025 against 0.024, because every pickup in that chain has already paid the whole line delay), and input diffusion moves the early window at four lines and not at two, since the input chain smears what arrives and at two lines almost nothing arrives.

**What survives.** The taps improve the mid window, the late window and the mixing time at every line count: at sixteen the mixing time drops a third, 244 ms to 163 ms. Two cautions: the cost is 2.0x the network at two lines and 3.4x at eight, which is cache misses rather than multiplies, and the normalisation treats the taps as incoherent with the line ends, so the whole response rises 0.7 to 2.4 dB. Above four lines the taps cost early density rather than buying it, 0.268 against 0.493.

**Re-run it with** `--bin plate`.

### Three delay lines, for a 120-degree tri-chorus

**The idea.** Classic tri-chorus voices sit 120° apart, so offer a three-line count.

**Why it is closed.** Line `i` of `n` is offset by `i/n` turns, so 120° needs `3 | n` and no power of two is divisible by three. It is not that the powers of two happen to miss it: 4 gives 0/90/180/270, 8 multiples of 45, 16 multiples of 22.5, and no power-of-two count can ever reach it. Proved rather than measured.

Admitting three would also cost: `DensitySpine::lines` snaps to a power of two and `set_max_lines` floors the ceiling to one, so both would give, and `effective_groups(3, 2)` is 1 while `effective_groups(3, 4)` is 3, so three of the four ring settings would silently deliver something else. `a_ring_count_is_never_silently_reduced` stands over that.

**For the sound rather than the number.** The hardware had three voices because three BBD lines was what the budget bought. The goal is voices whose sweeps never align, and four lines give four of them at 90°; what moved instead is the voice count, decoupled from the line count, so three sweeps can sit on four lines.

**Re-run it with** nothing; it is arithmetic.

## Decay and diffusion

### Compensating the decay fit

**The idea.** A correctly calibrated line measures about 20 % long, so correct it.

**Why it is closed.** The thing being compensated is a spread and every compensation offered is a scalar. *Scaling the per-pass gain down* trades a right mean for a right fit: the modes span 1.41 s to 4.87 s about a 2.0 s mean, so centring the late decay makes the early decay too fast, and `the_decay_gain_carries_no_diffusion_compensation` now fails if anyone tries it. *Calibrating on a T30 fit* makes "Decay" mean what a -5 to -35 dB least-squares will report, and at coefficient 0.65 the same band fits 2.14, 2.38, 2.67, 2.91 and 3.07 s over five successive 10 dB windows, so there is no window-independent number to calibrate against. *Capping the coefficient lower* is unnecessary and costs the density the allpasses are there to buy.

**The user-visible half of the fault does not exist.** Along the shipped spine every octave band lands within +6.4 % and -3.5 % of the request at every density. The 20 % came from holding diffusion at the spine's maximum while sweeping scatter to zero, a pair the spine cannot produce, since scatter finishes its ramp at density 0.70 and diffusion does not reach maximum until 1.0.

**Re-run it with** `--bin decayspread`.

### More per-line diffusion, to stop the tail ringing

**The idea.** A ringy tail means the per-line allpasses do not do enough.

**Why it is closed.** The tail is already as diffuse as ideal noise: 29.9 % spectral spread against 29.6 % for exponentially decaying Gaussian noise, and sweeping line diffusion from 0.30 to 0.80 and modulation from 0 to 1.5 ms moves it between 27 % and 41 % with no trend, which is a measure on its own noise floor. The fault was temporal, which no spectral measure sees. Peak pitch deviation is `2*pi*rate*depth`, so at 0.7 Hz the old 0.0375 ms cap gave 0.29 cents, inaudible even in direct comparison, against 3.8 cents at 0.5 ms; depth and rate are both controls now.

**A method note that cost a run.** The first attempt compared T60 in sixth-octave *steps* using an octave-*wide* filter, so adjacent bands were almost the same signal and every setting returned 0.0 % roughness. Resolution comes from the filter's bandwidth, not from how finely the centre frequency is stepped.

**Re-run it with** `--bin ringing`.

### Fixing a quantisation while a second one feeds it

**The idea.** The density macro zippers because the allpass delays round to whole samples, so make them fractional.

**Why it is half-closed.** It is the right fix and on its own it measures like no fix at all. The input chain went from 14.21 % of output RMS to 2.23 % and the per-line chain did not move, because `recompute_gains` took the per-pass gain from `line.loop_length as usize` and the loop length is fractional precisely once the delays inside it are. The delays stopped snapping and the gain went on snapping, held still across 1337 of 2000 steps of a sweep and then jumping. A quantisation that feeds a calibration is two quantisations. The full record is in `../primitives/allpass/README.md`.

**Re-run it with** `--bin zipper`.

## Lengthening

### A cookbook peaking section for each bell

**The idea.** A lengthening bell is a boost at one frequency, which is what `Biquad::peaking` is.

**Why it is closed.** It failed the stability sweep twice, for two reasons. A boost of a few hundredths of a dB, which is what a long decay at the bottom of the spectrum asks for, is the small difference between two nearly equal single-precision coefficients, and rounding took enough of it that the loop reached 1.000009 at 62.8 Hz with a 20 s decay and the bass at 4x. And a tall cookbook bell is wide in dB, its half-height points moving out as it grows, so at a 0.3 s decay under 1.5 kHz damping a row of them spaced for short bells reached 1.013. Capping the height at 12 dB cured the second and not the first. `x + (G - 1) bp(x)` cures both: a small boost is a small correction, and its skirt has the closed form the neighbour bound is built on. With it the cap does nothing, the sweep reading 0.99973 with the height uncapped, so the cap went too.

**Re-run it with** `a_lengthened_loop_stays_below_unity_at_every_frequency`, against a `Biquad::set_peaking` bell.

### Reading a bell's loss across its skirt

**The idea.** The damping pole loses less below a bell than at it, so size each bell against the smallest loss within a bandwidth of its centre.

**Why it is closed.** The sweep cannot tell it from reading the centre: 0.99973 either way, over the damping and bass settings that move the loss most. The cap on the factor leaves `L / 8` of margin, and neither the pole nor the shelf changes the loss by that much across a bell a third of an ERB wide.

**Re-run it with** `a_lengthened_loop_stays_below_unity_at_every_frequency`.

### A fixed grid of bells, one ERB apart

**The idea.** mjcourte/reverb-lab#151 as filed: the suppressor's grid, raised where partials are flagged, so no bell's centre ever moves.

**Why it is closed.** It lengthens less where it should and more where it should not. A partial between two centres gets the skirt of each, and the spacing rule lets only one of two neighbours be live, so the third harmonic of 220 Hz rang 1.6 times as long against 3.0 from a bell on the partial. A bell a full ERB wide covers the gap and the bands beside the partial with it: 1.5 to 1.8 times as long between harmonics, where a partial's own bell moves them 1.1. The reason the resonance folder gives against chasing bells is a cut sliding under held material, and a bell keyed to a tracked partial moves only as far as the partial does.

**Re-run it with** `--bin lengthen`, the grid arm.
