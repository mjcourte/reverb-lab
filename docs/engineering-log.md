# Engineering log

How this was measured, what the measurements said, and what had to be retracted when they
disagreed with the design. The front page is [README.md](../README.md); the decisions
themselves are in [docs/adr](adr/README.md), one record each.

This is the project's method rather than its history, which is why it is kept rather than
summarised. Several entries are retractions, and those are the useful ones: a figure that
turned out to be an artefact, a mechanism that was wrong, a test that passed for the wrong
reason. They are written in the order the work happened, so a section may be corrected by
a later one.

## Design stance

Three rules, from the design document this log absorbed when that document was retired.
Everything below is an application of one of them.

1. **Parameter space over preset lists.** Named sounds — hall, plate, tape — are *regions*
   in a continuous space, not separate algorithms. Where a named sound genuinely needs a
   different operator rather than different coefficients, say so explicitly instead of
   pretending a knob covers it. A spring is the clearest case of that, and it is why a
   spring is still a stretch goal rather than a setting.
2. **Measure, don't assert.** Every claim about decay, density or cost gets a number from
   `dsp-measure`. "Sounds about right" is not a decay time.
3. **One structure where one structure will do.** Delay, multi-tap and reverb are the same
   machine at different settings (ADR-0028). Duplicated signal paths are a last resort.

## Measuring

```
cargo run --release -p dsp-measure -- --t60 2.0 --damping 6000
```

Captures the impulse response, runs Schroeder backward integration, and fits T60 per
octave band against the requested value. Writes `out/ir.wav` and `out/edc.csv`.

**The bands are the measurement; broadband is not a decay time.** A damped tail is a sum
of bands decaying at different rates, so its curve bends and a single fitted exponential
depends on how much spectrum there is to integrate — which makes it a function of the
sample rate. It stays printed below the table, with that caveat, because it is still valid
for comparing two settings at one rate. See
[ADR-0023](adr/0023-quote-decay-per-band.md).

Reference output (48 kHz, 16 lines, scatter 1.0, line diffusion 0.6, T60 3.0 s,
damping 6 kHz):

```
  total delay      1342.4 ms (Jot wants >= 450.0 ms for this T60)

  band        T60      vs req    r^2
    125 Hz   2.880 s    -4.0 %  0.9984
    250 Hz   3.004 s    +0.1 %  0.9986
    500 Hz   2.997 s    -0.1 %  0.9990
   1000 Hz   2.813 s    -6.2 %  0.9998
   2000 Hz   2.408 s   -19.7 %  0.9997
   4000 Hz   1.784 s   -40.5 %  0.9995
   8000 Hz   1.091 s   -63.6 %  0.9990

  broadband   2.598 s   -13.4 %  0.9974
  Not comparable across sample rates: one exponential fitted to bands that
  decay at different rates. The same request reads 10-20 % shorter at
  192 kHz than at 44.1 kHz, by an amount that depends on the request.
  Quote the bands.

decaying into silence, ns/sample:
  FTZ+DAZ on   231.05
  FTZ+DAZ off  349.38   (1.5x)
```

### Mode density

Sixteen lines total about 1340 ms of delay at default diffusion, and Jot's criterion wants
`total_delay >= 0.15 * T60`, so that supports a smooth tail out to roughly 8.9 s. (The
figure moves with diffusion, which lengthens each loop.)
The harness prints `<-- UNDER` whenever you ask for more than the current network
can carry, which happens at low line counts.

The low bands landing within a couple of percent of the requested T60 is the check
that `util::feedback_gain`, the loop-length correction for the per-line allpasses,
and the topology all agree. The falling gradient above 1 kHz is the damping filter.

### What a ping-pong delay actually needs

Three things at once, and dropping any one of them stops it alternating:

1. **A mono source.** Channel Mode's mono modes sum before the delay sees anything.
2. **Feedback that crosses rather than returns to itself.** Cross-feed at 100 % — the
   direct path is `1 - crossfeed`, so at 100 % nothing feeds back into its own line.
3. **The signal entering one side first.** This is **Delay Input**, at 100 %.

The third is easy to miss and was missing here. Cross-feed alone cannot make a ping-pong
out of a mono source: feed both lines the same signal with the same time and feedback and
the two lines are *identical*, so their outputs are identical and the result is mono
however much cross-feed is applied. The asymmetry has to come from the input. Measured,
with the delay at 300 ms both sides:

```
  Delay Input 100 %, cross-feed 100 %     Delay Input 0 %, cross-feed 100 %
      299.2 ms  L                             299.2 ms  L = R
      599.2 ms  R                             599.2 ms  L = R
      899.2 ms  L                             899.2 ms  L = R
     1199.2 ms  R                            1199.2 ms  L = R
     1499.1 ms  L
```

The left column alternates sides one delay apart, which is the definition. The right
column is the bug: both lines fed equally, outputs identical, nothing able to lead. The
delay's two lines are already hard-panned opposite — line L to the left output, line R to
the right — so once the input is asymmetric the panning takes care of itself.

There is a test asserting all three conditions, including that consecutive repeats land on
opposite sides and are spaced one delay apart rather than two.

### Channel modes

REAPER has no mono tracks, so a mono source arrives as two identical channels and the
plugin cannot tell that from genuinely stereo material. **Channel Mode** says which it is:

| Mode | Input | Output | Sides |
| --- | --- | --- | --- |
| Mono → Mono | summed | collapsed | n/a |
| Mono → Stereo | summed | stereo | coupled |
| Stereo → Stereo | kept separate | stereo | coupled |
| Dual Mono | kept separate | stereo | independent |

Mono → Stereo is the default and the usual choice for a mono source: it sums the input but
lets the wet path develop its own stereo field. The collapse in Mono → Mono happens at the
very end, after that field has developed, because summing earlier would throw away the work.

In the stereo modes the late network carries the input's stereo position via a mid/side
split: the mid goes through the input diffusers as before, and the side is scaled by each
line's own pan and added, so a hard-left source excites the left-panned lines and leaves
the right-panned ones alone. That costs one multiply-add per line rather than a second set
of allpasses. Measured on a hard-left impulse, early energy sits **4.62× louder on the
left** against 1.11× (near-neutral) when summing to mono. At zero it is bit-exact the old
mono-summing behaviour, and there is a test asserting a stereo input and its own mono sum
produce identical output sample for sample.

**Dual Mono is honest but incomplete.** It forces the delay's cross-feed off, so the delay
really is two independent lines. The late network still shares one mixing matrix across
all its lines, so its two sides are *not* fully independent. A genuinely dual-mono tail
needs two disjoint sub-networks, which is the Rings topology. That topology was built,
and the tail it gives is genuinely dual mono — though only after the input vector was
fixed to feed one line per ring, which took until R22 and is its own entry below.

### Tempo sync

**Tempo Sync** plus a division per channel, from 1/32 to 1/1 with dotted and triplet
variants. Host tempo comes from the transport, with a 120 bpm fallback because a host may
report none when stopped.

Two decisions, both of which the backlog had left open:

**Offsets stay a percentage of the synced time.** With sync on and an offset, the right
side lands off the grid by a fixed proportion of the beat — which is swing, and useful.
Absolute offsets would instead drift against the tempo as it changed, which nothing wants.

**The clamp is the delay's physical capacity, not the Delay Range.** Range is only a curve
for the manual knob: it decides how the knob's travel maps to time, and once a division is
driving the time there is no knob to shape. Clamping to Range would make a synced 1/1 at
60 bpm depend on a control that is otherwise doing nothing. The clamp still bites at the
extremes — 1/1 at 60 bpm is 4 s against a 2 s capacity, so it sits on the ceiling.

Divisions are tested against hand-checkable values at 120 bpm, where a quarter note is
exactly 500 ms, and separately as *relations* — dotted is one and a half, triplet is two
thirds — so a wrong constant cannot pass by matching an equally wrong expectation.

### The ring as a position, not a mode

**Ring Amount** sweeps continuously from the identity to the full ring. It had to be a
mode before, and the reason is worth stating precisely because it is a real obstruction
rather than a missing feature: an `n`-cycle permutation has determinant `(-1)^(n-1)`, so
over an **even** line count it is a reflection, it sits outside SO(n), and **no continuous
path to it from the identity exists at all**. No cleverer interpolation helps.

Negating the wrap-around entry — the last line returning to the first with inverted
polarity — multiplies the determinant by −1 and so lands back in SO(n). The notes here
previously claimed that trick gives +1 "at every `n`", and that was wrong: for odd `n` the
plain cycle is *already* +1 and the flip would spoil it. The numerical check that appeared
to confirm the claim had only ever been run at n = 2, 4, 8 and 16. The real rule is a pair
of cases, and exactly one of the two is a rotation at any length:

| ring length | plain cycle | signed cycle | used |
| --- | --- | --- | --- |
| even | −1 (reflection) | +1 | signed |
| odd | +1 | −1 | plain |

There is now a test asserting the determinant is +1 at lengths 2 through 16, odd ones
included, which is the claim the whole control rests on.

So full Ring Amount inverts polarity once per lap when the ring length is even. That is a
deliberate change of sound, and it is the price of continuity — you may have the plain even
cycle or a continuous control, not both. At sixteen lines it is one inversion per sixteen
laps, by which point damping and diffusion have smeared the signal past recognising; at two
lines it is plainly audible, and there it breaks up the period-two symmetry that makes
short rings ring.

The interpolation is a closed form rather than a matrix logarithm. With eigenvalues
`exp(i*theta_k)`, the projectors give

```
  S^t[q][p] = (1/m) * sum_k cos(theta_k * (t + p - q))
```

the imaginary parts cancelling because the eigenvalues are conjugate-paired. At `t = 1`
that is exactly the permutation. **One subtlety cost a failing test:** `theta_k` must be
the *principal* argument. An angle and that angle plus 2*pi are the same eigenvalue, so
they agree at `t = 1` and disagree everywhere in between; taking `pi*(2k+1)/m` raw put the
path outside the orthogonal group, and at two lines produced an all-zero matrix half way
along. Orthogonality is checked at twenty-one points across six line counts and three
group counts, and the path is checked for jumps at two hundred points.

### Per-line delay feedback, and matching tails

Two sides with different delay times do not decay over the same span at equal feedback.
Amplitude after `k` repeats is `g^k` at time `k * tau`, so equal T60 needs
`tau_l / ln(g_l) = tau_r / ln(g_r)`, that is:

```
  g_r = g_l ^ (tau_r / tau_l)
```

The shorter line repeats more often per second and so needs the *higher* feedback. For a
quarter note against a dotted eighth the exponent is 0.75 exactly. Measured, with
`g_l = 0.6` and `g_r = 0.6^0.75 = 0.682`:

```
  matched    : L 5.999 s   R 5.999 s
  unmatched  : L 5.999 s   R 4.499 s
```

The unmatched ratio is 0.75, as the arithmetic says it must be. **Feedback Link** defaults
on, so one knob still drives both and every existing preset is unchanged. The Dual Mono
Delay preset uses it: tempo locked, 1/4 against 1/8 dotted, feedback matched.

Cross-feed mixes the two loops, so the matching holds exactly only while the sides are
independent — which is the case it exists for.

### Preset tuning from dogfooding

**Tape Echo** had modulation at 0.15, which on the Short range's 30 ms maximum is 4.5 ms.
At the preset's 0.55 Hz that is `2*pi*rate*depth` = **26.7 cents** of peak pitch
deviation, where real tape wow and flutter is 1 to 3.5 cents. It read as vibrato rather
than tape, and a feedback delay re-applies the offset every pass so late repeats drift
further still. Now 0.02, which is 3.6 cents.

**Slapback** was halfway between a short room and a single-repeat delay, and the cause was
the sides being 110 and 125 ms: two distinct slaps 15 ms apart is a doubling effect, and
it smears into room-like width. Now linked and equal at 115 ms, with the late network
silent — one crisp repeat. The room reading is already covered by Ambience and Room, so
committing this one to the delay leaves no gap.

**Reduced line counts on the simple presets.** `Lines (Max)` is a CPU ceiling and nothing
else, so where the late network is silent — Slapback, Ping Pong Delay, Chorus, Flange — a
cap of four costs nothing in sound and saves the work. This is also a reminder that line
count is cheaper than it looks for density: the rings measurement showed density comes
from the per-line allpasses, not from how many lines there are.

### The pan pattern was biased left

Reports of energy favouring the left channel, and of the Circulating Delay preset sitting
on a single pan position. One cause for both. The pattern was
`sign * (0.3 + 0.7 * i / (n - 1))`: the magnitude ramped with the line index while the
*odd* indices carried the minus sign, so the left side always drew the larger magnitudes.
Every line count came out biased, and worst at the small ones:

```
  n     pans                                      sum
  2     +0.30 -1.00                            -0.700
  4     +0.30 -0.53 +0.77 -1.00                -0.467
  16    +0.30 -0.35 ... +0.95 -1.00            -0.373
```

At two lines that is one tap at +0.30 and one at -1.00, which reads as a single hard-left
position with a weak partner rather than as a stereo pair — exactly the Circulating
complaint, since at density 0.10 the density spine picks two lines.

Magnitudes now come in pairs, each used once on either side, descending from the outside
in, so the positions sum to **exactly zero at every line count**. Descending matters for
rings: lines are ordered by delay length, so the shortest and loudest delays get the
widest positions and consecutive lines always sit on opposite sides. Circulating Delay now
measures hard-panned alternating taps:

```
  2 lines, pans [+1.00 -1.00]
     23.0 ms  L 0.000  R 1.000   RIGHT
    150.1 ms  L 0.665  R 0.000   LEFT
    173.1 ms  L 0.000  R 0.370   RIGHT
```

The remaining whole-tail bias toward the injection side is intended: Input Focus puts
everything into line 0 on purpose, so the pattern starts at one edge and walks.

A related trap worth recording: **`Lines (Max)` is a ceiling, not the count.** The density
spine chooses the actual number within it, and at density 0.10 that is two however high
the ceiling. Circulating Delay asked for four and got two. Raising density to reach four
also raises diffusion to 0.58, which smears the discrete taps the preset exists to show —
so many lines with little diffusion is not reachable through the density macro at all.
That tension is real and is what the backlog's second-spine items are about.

### Micropitch, and why a few cents is a different problem from a semitone

A delay-line pitch shifter reads at a different rate from the write, so the read pointer
drifts and has to be spliced back periodically. The splice is the whole problem. How often
it comes round is `window / |1 - ratio|`, and that term is the entire feasibility argument:

```
  detune        ratio       splices every
  3 cents       1.001734    28.8 s
  9 cents       1.005205     9.6 s
  50 cents      1.029302     1.7 s
  an octave     2.0         0.050 s
```

Nearly two hundred times rarer at nine cents than at an octave. The splice also falls on a
crossfade between two taps half a window apart, so when one reaches its splice the other
is at full gain in the middle of its own life. The artefact that dominates a real pitch
shifter is here a once-every-ten-seconds event underneath a tap at unity.

The crossfade is `sin²`/`cos²`, which sum to exactly 1, rather than the equal-power
`sin`/`cos` pair. The two taps carry the *same* signal at different delays, so they are
strongly correlated and their amplitudes add; an equal-power pair would bulge 3 dB in the
middle of every crossfade, and at ten-second intervals that is a slow swell, which is more
obvious than a wobble, not less.

**Two sign errors worth recording, both caught by measuring rather than reading.**

The first: a *growing* delay reads further behind, which stretches the waveform and
**lowers** the pitch. I had it the other way round, so the channel asked for +3 cents
measured −2.990. The variables are named `lowering` and `raising` now rather than leaving
the relationship to be re-derived.

The second was subtler and only showed up at the top of the range. The downward side is
the **reciprocal** of the upward one, `1/r`, not its mirror `2 − r`. Those agree to first
order and then stop: at 40 cents the mirror measured −40.90 against the −40.00 asked for,
while the upward side was out by 0.045. Two phases instead of one shared one cost a float
and made the pair exact. It also meant giving up a tidiness I had just finished
documenting — that both sides splice together — which they no longer do, and which nobody
can hear at these intervals.

### Cents accuracy (M3), and an outlier that explained itself

A pitch is a period, and a settled tone has clean zero crossings, so this needs no FFT:
count upward crossings, take the span end to end rather than averaging differences, and
convert the ratio. Over six seconds that resolves thousandths of a cent.

```
  asked      left        right       worst error
      1     -1.001      +1.002       0.002
      9     -8.955      +8.986       0.045
     20    -19.982     +19.959       0.041
     50    -49.998     +50.027       0.027
```

Then the sweep across the band threw up one bad reading: 440 Hz, 1 kHz, 4 kHz and 10 kHz
all landed within 0.045, and **110 Hz read 9.78 instead of 9.00**.

The tempting explanation is low frequency. The real one is that the two taps sit half a
window apart — 1200 samples — and every carrier that read cleanly happens to put a
near-integer number of periods in that gap: 25 at 1 kHz, 100 at 4 kHz, 250 at 10 kHz, 11
at 440 Hz. 110 Hz puts 2.75 there. Two copies of a sine a fractional period apart sum to a
resultant whose phase moves as the crossfade gains change, and a moving phase *is* a pitch
offset.

That is a testable distinction, so it was tested. If the gap is what matters, a **high**
carrier with a half-integer gap must fail the same way:

```
  carrier    gap(periods)    error
  1000 Hz       25.00        0.045
  1020 Hz       25.50        0.154
  1040 Hz       26.00        0.043
  1060 Hz       26.50        0.148
   110 Hz        2.75        0.801
   120 Hz        3.00        0.044
```

It does. Integer gaps are clean, half-integer gaps are not, and the penalty grows as the
gap shrinks — which is why 110 Hz is the worst case rather than a special one. This is
inherent to the two-tap method and not a defect to be fixed; what it means is that a
zero-crossing count is the wrong instrument for this particular question. The next section
says what the right one found.

**A correction from M2, which is why both tools exist.** The paragraph above concluded
that the figure quoted is a mean pitch with a wobble around it. The wobble is real, but
the claim that the *mean* was 0.8 cents high at 110 Hz was wrong, and the ridge
measurement is what showed it:

```
  carrier     target      ridge mean    wander(+-)   in cents
   110 Hz     110.57        110.58         0.036       0.556
  1000 Hz    1005.21       1005.14         0.031       0.054
```

The ridge puts the mean pitch at 110.58 against a target of 110.57 — accurate to about a
sixth of a cent — and the wander at ±0.556 cents, ten times the figure at 1 kHz. So the
pitch is right on average and wanders; the tap-phase gap biases **the zero-crossing
count**, not the pitch. Counting crossings of a waveform whose two components drift in
relative phase turns a symmetric wander into an asymmetric bias, and reports it as a mean.

Which is the better measurement is not a matter of taste here: the ridge tracks the
spectral peak, and the gap affects where the summed waveform crosses zero without moving
where its energy sits. Zero crossings remain the right tool for a clean tone and the wrong
one for this, and it took the second method to find out.

### Group delay without unwrapping phase (M1)

This item sat in the backlog for a long time with the note "needs unwrapped phase, so this
is the first genuinely justified case for an FFT dependency". Half right. It needs the
FFT; it does not need unwrapping, and that is the only reason it is tractable at all.
Unwrapping the phase of a diffuse reverb tail is hopeless in practice — the phase of a
late field is essentially random, and an unwrapper has no way to tell a real 2π step from
noise. The standard identity sidesteps it:

```
  tau(w) = Re{ FFT(n * h[n]) / FFT(h[n]) }
```

Two transforms, one divide, no branch cuts. It falls out of differentiating
`H(w) = |H|e^(-j phi)` and noticing that multiplying by `n` in time is differentiating in
frequency.

**Validated against cases with known answers**, because a measurement tool that has never
been checked against analysis is a source of confident wrong numbers. A pure delay of `M`
samples has group delay exactly `M` at every frequency:

```
  delay   measured(100 Hz-15 kHz)   spread    error
      1           1.0000           0.0000    0
     17          17.0000           0.0000    0
    128         128.0000           0.0000    0
   1000        1000.0000           0.0001    0
```

Exact. That is the tool's error floor, and it is nothing.

**A claim I had to retract between writing the function and reading its output.** The
second check was headed "flat group delay is what makes them allpass" and then printed a
spread larger than its own mean underneath. The heading was simply wrong: allpass means
`|H(w)| = 1`, flat in **magnitude**. A Schroeder allpass's group delay swings wildly on
purpose, and that swing *is* the diffusion — a frequency-independent delay would smear
nothing. Reframed, it is still an analytic check, just of a different claim: for delay `M`
and gain `g` the group delay oscillates between `M(1-g)/(1+g)` and `M(1+g)/(1-g)`, with a
mean over frequency of exactly `M`.

```
  chain          mean(samples)   expected   spread   swing predicted
  1 allpass          222.22        222      307.86   39..1258
  2 allpasses        666.04        665      725.34   117..3768
  4 allpasses       2215.98       2214     1797.10   391..12546
```

Means landing within two samples of theory, spreads inside the predicted swing.

And the baseline the spring stretch goal would have to depart from:

```
  band            mean(ms)   spread(ms)
  100-500 Hz       157.86      143.42
  500 Hz-2 kHz     178.05      265.30
  2-8 kHz          157.15      177.97
  8-16 kHz         139.86      131.92
```

Large spread, flat mean. That is a diffuse field, not dispersion: energy arrives at all
delays at every frequency about equally. A spring would show the **mean** sloping with
frequency, and this is the number that claim would have to beat.

### The instantaneous-frequency ridge (M2)

The loudest bin per frame, refined by fitting a parabola through the peak and its two
neighbours in the log domain, tracked over time. A bin here is 5.9 Hz wide, which is
useless on its own for a nine-cent question where the whole effect is 5 Hz at 1 kHz; the
fit recovers the peak to a small fraction of a bin. Checked against a signal whose
frequency is known at every instant — a linear chirp from 500 Hz to 5 kHz over 2 s, true
slope 2250 Hz/s:

```
  frames 43   measured slope 2250.1 Hz/s   error 0.00 %
```

Which is the accuracy available for judging a spring's chirp, should that ever get built.

**It immediately overturned a conclusion from M3.** The cents measurement found 110 Hz
reading 9.78 against the 9.00 asked for, and I attributed it to the two-tap crossfade
biasing the pitch. The ridge disagrees:

```
  carrier     target      ridge mean    wander(+-)   in cents
   110 Hz     110.57        110.58         0.036       0.556
  1000 Hz    1005.21       1005.14         0.031       0.054
```

The mean pitch at 110 Hz is **right** — 110.58 against a target of 110.57, about a sixth
of a cent — and what the tap gap actually produces is a ±0.556 cent wander, ten times the
figure at 1 kHz. So the pitch is accurate on average and wanders; the gap biases the
*zero-crossing count*, not the pitch. Counting crossings of a waveform whose two
components drift in relative phase turns a symmetric wander into an asymmetric bias and
reports it as a mean.

Which method to believe is not a matter of taste: the ridge tracks where the energy sits,
and the tap gap moves where the summed waveform crosses zero without moving that. Zero
crossings are the right instrument for a clean tone and the wrong one here, and it took
the second method to find out — which is the entire argument for building M2 rather than
declaring M3 sufficient.

### The region map (M4)

`regions::notate` can describe any point in words, but outside every landmark it projects
onto the two nearest centres and reports progress between them. That form cannot say
"outside the volume those two span": it reads the same whether you are on the line from
Room to Hall or a long way off it in a third direction. The answer is a picture, and it
belongs in the editor.

**The projection is a lie, so the colour tells the truth.** The space has three axes —
density, size in octaves, brightness in octaves — and a map has two. Dropping brightness onto a
side strip means a point can sit inside a region's *ellipse* while being nowhere near that
region, because it is outside in the axis the main panel does not show.

So membership is decided by the real three-axis distance and used to colour the outline: a
filled region is one you are genuinely inside, an outlined one is not, however much the
ellipse looks like it contains the marker. The picture can mislead about position; it
cannot mislead about membership. The side strip carries each region's damping band for the
same reason — the dropped axis is made visible rather than merely absent — and the
notation line sits underneath, with the distance to the nearest landmark spelled out
whenever that distance is greater than one.

The bounds come from the landmarks themselves rather than being chosen, so adding a region
cannot put it off the edge of its own map.

### The matrix library that could not be used, and the fix that was free

R13 asked whether `glam` would beat the hand-rolled matrix work. It cannot be tried:
`glam` stops at `Mat4` and this is up to 16x16, so it would have to become a block
decomposition — more code rather than less, which was the argument for it.

The cost was never the arithmetic. `apply` ran `for j in 0..self.n`, a runtime bound, and
that is what stopped LLVM unrolling and vectorising the inner product. Three variants
separate the cause from the symptom:

```
  lines    dynamic    fixed 16x16    fixed rows only    chunked    dispatched
      4       8.57          35.95              29.97      44.46          3.10
      8      15.26          36.78              29.00      43.53          8.17
     16      70.44          36.55              70.29      43.43         38.49
```

**Fixing the row bound alone changed nothing** — 70.29 against 70.44. Fixing the column
bound as well nearly halved it. So the inner product was the whole problem, and the fix is
to let the compiler see its length.

Fixing both at 16 wins at 16 lines and loses badly below, because it does 256 multiply-adds
where four lines need 16. Dispatching once a sample to a const-generic body gives both
bounds at every count and wins everywhere: 2.8x at four lines, 1.9x at eight, 1.8x at
sixteen. Five instantiations cover everything reachable, because R11 made line counts
powers of two.

No dependency, and a library would have needed the same insight to do any better.

### P1, measured rather than assumed: the matrix was 11 %, not a third

Rolled in here because it is the same investigation. P1 proposed a block transpose, and
that pattern cannot apply: it vectorises across *time*, and an FDN is a feedback network —
sample k+1 does not exist until sample k has been mixed and written back. The parallelism
an FDN has is across *lines*.

```
  lines    network    matvec    matvec %    per line    per line/n
      1      45.9 ns    1.9 ns       4.2 %    43.9 ns      43.93 ns
      4      75.6 ns    2.8 ns       3.7 %    72.8 ns      18.19 ns
     16     315.9 ns   35.9 ns      11.4 %   280.0 ns      17.50 ns
```

Fitting those: about **29 ns fixed** (the input diffuser chain, which no line count
divides), **16 ns a line**, and the matvec on top. Per-line work is roughly 80 % of the
network and the matrix 11 % — so the part R13 fixed was never the expensive part, and the
ticket's own guess that this was "a tidiness argument more than a speed one" was nearer
than my guess that the matvec was a third of the cost.

**The memory hypothesis was wrong, and the measurement said so.** The obvious next claim is
that 16 delay lines plus 64 allpasses overflow cache and the loop is waiting on memory, in
which case vectorising arithmetic would be pointless. `size` scales every delay without
changing a single operation, so it tests exactly that:

```
  size    16 lines    vs smallest
  0.25     298.0 ns          0.97x
  1.00     318.1 ns          1.03x
  2.00     326.6 ns          1.06x
```

Eight times the memory for about a tenth more time. Not memory-bound — and the reason is
that every read and write head advances one sample per sample, which makes these sixteen
*linear* streams, the one pattern hardware prefetchers are built for. Footprint is almost
irrelevant; the access order is what matters.

So what remains is **dependency-chain latency**: a delay read, a damping pole, a shelf and
four allpasses in series, each waiting on the one before. That is the case SIMD across
lines is genuinely good at, because the chains are serial within a line and independent
between lines, so four lanes carry four chains and the latency is paid once instead of four
times.

This makes P1 **better** motivated than before, not worse — but it is still a large
structural change for 1.5 % of a core becoming perhaps 1 %. It needs the per-line state
turned inside out, one array per filter over lines rather than one filter per line, and the
delay buffers interleaved so a lane's samples are contiguous. Left open with that written
down, rather than attempted.

### A gate with five controls, and why two would not do

A gate with threshold and depth is a switch, and a switch on real material chatters:
anything hovering near the threshold opens and shuts at the rate of its own envelope
ripple. Everything else in the module exists either to stop that or to shape what happens
once it has been stopped.

```
  attack knob    10-90 % open    ratio to the knob
      0.10 ms         0.23 ms             2.29x
      1.00 ms         2.21 ms             2.21x
     50.00 ms       109.85 ms             2.20x

  hold knob      stays open      detector fall
      0.0 ms        19.5 ms           19.5 ms
     25.0 ms        44.5 ms           19.5 ms
    250.0 ms       269.5 ms           19.5 ms

  threshold -20.0 dB, hysteresis 3.0 dB
  opens rising at   -19.9 dB
  closes falling at -23.1 dB
  measured window     3.2 dB

  ratio      gain at -30 dB in
    1.0                 0.0 dB
    2.0               -10.0 dB
    4.0               -30.0 dB
    8.0               -60.0 dB   (the range floor)
```

**A time control is a time constant, not a data-sheet figure.** A one-pole approaches its
target asymptotically, so it never arrives and "attack time" has to be defined rather than
assumed. Here it is the interval over which the remaining distance falls by a factor of e,
which makes the 10–90 % figure a hardware spec would quote about 2.2 times larger — and
the measurement agrees to two decimal places across three orders of magnitude. Both
numbers are now written down, which is cheaper than rediscovering the ratio later.

**Hold overshoots by a constant, not a proportion.** Every setting stays open 19.5 ms
longer than asked, because hold starts when the detector falls past the close level rather
than when the signal stops, and that fall is the detector's own 10 ms time constant
covering about two constants' worth of distance. A constant offset is the right shape: it
means hold still does what the knob says, with a fixed latency rather than a scaling error.

**Gate and expander are one knob.** The desks this follows have a mode switch between a
hard gate and a 2:1 expander. The ratio column shows why that is not worth two controls:
at 1:1 nothing happens, 2:1 and 4:1 are genuine expanders that thin quiet passages, and by
8:1 the curve has already hit the range floor and nothing can tell it from a gate. The
switch is a special case of the knob.

**Hysteresis is fixed at 3 dB and is not exposed.** On the hardware it is an internal
margin, and a control for it would only be a way to switch the fix off. The sweep opens at
−19.9 dB and closes at −23.1 dB, which is the 3 dB window plus the 0.1 dB step the sweep
uses.

**Stereo is linked and has no setting.** One detector reads both channels and one gain is
applied to both. A gate with per-channel gains moves the stereo image every time it opens,
because the two sides cross the threshold at different moments. The unlinked version has
no use, so there is nothing to choose.

**Two positions, two different devices.** Across the wet output the tail is cut off when
the source stops, which is the gated-reverb sound, and it is keyed from the dry signal
rather than the tail: self-keying would follow the tail's own smooth decay and merely
shorten it. Ahead of the effects it gates what the delay and the network are fed, so quiet
playing never earns a tail. Either way the dry path the listener hears underneath is
untouched, which is why the effects read a separate `fed_*` copy.

### A panic in `process` that the guard was not guarding

Found while adding buffers to the same machinery. `activate` resized the per-block buffers
from a list, and three of them — `send_r`, `din_l`, `din_r` — were never on it: they were
sized once at construction to 16384 and left there. The guard at the top of `process` only
measured `dry_l`, which *was* on the list, so a host negotiating a block larger than 16384
passed the guard and then indexed off the end of `din_l`.

A panic on the audio thread, which this crate's first design rule forbids. Reaching it
needs a host asking for more than 16384 samples a block, which is why nothing had.

The fix is two-sided. All the buffers are on the list now, and the guard asks the buffers
how long they actually are rather than trusting one of them, so the next omission is a
refused block instead of a crash. The sizing moved into its own method because `activate`
needs a host context a test cannot supply — which is exactly how three buffers stayed off
the list unnoticed — and `every_block_buffer_is_sized_for_the_whole_block` now crosses the
list that resizes against the list that measures. Removing `din_l` from the resize list
again fails it with `after sizing for 32768 the shortest buffer is 16384`.

### Tooltips, and the one failure worth testing for

Forty-eight controls and a Notes block carrying three paragraphs, two of which were
explaining particular controls from across the window.

**Where the words live decided the design.** The obvious shape is a fifth argument on each
control helper, which puts the text next to the control. It also makes the only failure
that matters invisible: a call site that passes no text still compiles and the row still
draws, so a parameter added later quietly has no explanation. Keyed on the parameter's own
`name()` instead, the set of explanations can be checked against the set of parameters the
host actually sees:

```
48 of 48 parameters have no hover text: Channel Mode, Mix, Output, Micropitch, ...
```

That is the test on an empty table, and it is also how the table got written — the check
named all 48 before any of the text existed, so there was no list to keep in step by hand.
The editor helpers gained no argument; `help(name)` is consulted inside them.

**Where it attaches.** To the whole row rather than the label, so hovering the slider
explains it too. The label is the smaller target and not the one the hand is already
moving toward.

**What it does not say.** Ranges and units, which the slider already shows. Repeating them
would only create a second place to be wrong. What is worth saying is the interaction a
control has with another one, because that is what no amount of turning the knob reveals —
that Micropitch does nothing while its Mix is at zero, that Delay Time L is ignored under
sync, that an offset under sync is swing because it is a proportion of the beat rather than
a fixed number of milliseconds.

**Two notes moved and one stayed.** The Lines (Max) and Input Focus paragraphs belonged on
their controls. The third is about slider gestures rather than any parameter, so it stayed
and now also says that hovering works — a tooltip nobody knows about is not a tooltip. That
took the Notes block from 180 pixels to 88, which leaves the third column the tallest by 62
rather than 154.

**Not verified by eye.** Nothing in this project renders a glyph, which is how the tofu bug
got in. The test proves every parameter has text and that the text compiles into the
binary; it does not prove a tooltip appears on hover. That still needs a look in the host.

### The macro trait that turned out to belong in the tests

Density, tone and character look like one thing wearing three hats: a scalar in, several
internal settings out. The obvious move is a `Macro` trait, and it is wrong.

**There is no call site to serve.** All three are invoked by name in `process`. Their
targets are different types — two drive an `Fdn`, one a `StereoDelay` — and `apply_to`
does not even have the same arity, because character needs a base damping to scale
against. A trait would have added a layer and dispatched nothing.

**What was actually duplicated was the testing.** Each macro had its own "every leg is
monotonic" test: the same loop written three times, with the direction of each leg spelled
out by hand at every comparison, and the tolerance handled a little differently each time.
The density version gave `lines()` no tolerance because it is an integer and gave the
other five `1e-6`; the tone version used none at all; character used `1e-6` on everything.

The cost of that is not the duplicated lines. It is that **adding a leg to a macro meant
remembering to add an assertion for it, and nothing failed if you forgot.** Each macro now
has one `legs()` returning every output named, which both shared checks read, so a leg is
covered by both the moment it exists:

```rust
each_leg_moves_as_declared("tone", 100, &[
    ("damping_hz", Dir::Up),
    ("bass_multiply", Dir::Down),
    ("lf_crossover_hz", Dir::Up),
], legs);
```

**Declared, not inferred.** Taking each direction from the endpoints would have been
tidier and strictly weaker: a leg that reversed its meaning entirely would still pass,
because the inference would follow it. The table is the claim; the check tests it.

**A check nobody has tried to break is not a check.** Four mutations, each caught:

```
  leg declared Up that falls      tone: leg `bass_multiply` is declared Up but went 1.8 -> 1.7875664
  leg left out of the table       density: 6 legs sampled but 5 declared
  limit tightened under the curve tone: leg `damping_hz` reached 8065.368 at amount 0.15
  leg name misspelt in the table  tone: no leg named `bass_muliply`
```

The second is the one worth having. Dropping a leg from the table is the exact mistake the
old tests failed silently on, and it is now the loudest failure of the four.

### How many allpasses per line? Four, measured

`DIFFUSERS_PER_LINE` had been a hard-coded 2 since the network was built — a number
nobody chose on evidence. Echo density and CPU are both already measurable, so the
question was answerable rather than arguable. The count is a compile-time constant, so
the sweep means rebuilding, which is the right trade while the question is open: making
it a runtime knob is itself part of the answer and should not be assumed first.

```
  per line   mixing time (16 lines, density 1.0)   density at 50 ms   ns/sample (16)
         1                                155 ms              0.637            242.5
         2                                150 ms              0.765            252.5
         3                                 95 ms              0.919            287.8
         4                                 55 ms              0.962            341.2
```

Four roughly **triples the speed of mixing** for 35 % more CPU, which on a figure this
small is 1.21 % of a core going to 1.64 %. The sparse end changes qualitatively as well:
at density 0.5 on eight lines, one and two diffusers never reach the mixing threshold at
all, while three and four get there in about 450 ms.

**Which statistic to trust.** Mixing time is a threshold crossing and jumps about — the
eight-line figures went 265, 235, 260, 75 ms across the sweep, which is not a trend.
Density at a fixed time is monotonic and clean (0.305, 0.496, 0.647, 0.788 for the same
runs), so that is the one the decision rests on. A few readings come out just above 1.0,
which is estimator noise rather than a response more Gaussian than noise.

**What it cost beyond CPU.** The extra allpasses lengthen each loop, and measured T60
drifted from 1.68–1.79 s to 1.64–1.74 s against a 2.0 s request. That is a pre-existing
bias getting slightly worse, not a new fault, but it is a real cost and the clean end of
the spine is unaffected: density 0.0 to 0.2 still never mixes, which is what the clean
end is for.

### Diffusion audit, against what the literature asks for

Prompted by a survey of how commercial lush reverbs are built. Taking its list point by
point, rather than adopting it:

**Already here.** A 16-line FDN over mutually prime delays with an orthogonal matrix —
and ours is orthogonal at *every* setting of its axis, not only at the Hadamard corner,
which is what makes freeze and matrix modulation safe. Frequency-dependent damping
inside each loop (one-pole low-pass plus a low shelf). Soft clipping and bit reduction
in the loop, both measured. Input diffusion of 4 series allpasses at 3.6–12.7 ms, which
is inside the 4-to-8 range the literature suggests, at the bottom of it.

**Missing, and cheap.** The line modulation runs **one LFO** with a per-line phase
offset, so all sixteen lines sweep at the same rate and their motion is correlated. The
recommendation is several asynchronous LFOs, and the reason given is exactly the fault
this is supposed to prevent — a network that breathes in unison still has a standing
character. Spreading the rates per line is a few lines of code.

**Also worth noting.** The input diffuser delays are not mutually prime in samples: at
48 kHz they are 228, 172, 611 and 446, and three of the four are even. The *lines* are
prime; the input chain never was. It is specified in milliseconds, so primality is
sample-rate dependent and cannot hold everywhere, but the shared factor of two is
avoidable.

**Missing, and not cheap.** Shimmer — an octave shifter inside the feedback path — for
which the micropitch work is the groundwork, though an octave splices 190 times more
often than nine cents and that is the whole difficulty. A bloom envelope follower
driving feedback or pre-delay.

**On a third topology.** A Dattorro figure-eight is not a third `Topology`, because
`Topology` selects the mixing matrix *within* an FDN and the figure-eight is a different
network shape: two cross-coupled allpass loops with specific pickup taps, not an N×N
matrix over N delay lines. A two-line FDN with in-line allpasses is close to its skeleton
and we nearly have that already, but the sound comes from the tap structure and the
modulated input allpass, neither of which the matrix abstraction can express. It belongs
beside `Fdn` as a sibling architecture, not inside it.

### The lo-fi whistle was the hold, not the aliasing

Reported twice. The first round found the anti-alias filter in front of the decimator was
giving only 4–6 dB of suppression, replaced it with a 4th-order Butterworth worth 8.6–23
dB more, and the noise was still there. So the remaining component was something else,
and the "~8 kHz" in the report was the clue worth chasing.

**The first measurement found nothing, for a dull reason.** Taking the loudest bin in the
quiet window dutifully reported 428 Hz at every setting: the loudest thing in a decaying
tail is the tail. The complaint was about content a 6 kHz low-pass removes, so the search
had to start above the signal rather than at the peak.

Above 4 kHz, it tracked immediately:

```
  downsample   fs/F predicted   measured peak
        2.00            24000           23572
        3.03            15842           15416
        4.00            12000           11572
```

Not the fold point, and not the filter corner — both of which sit at *half* these
figures. The peak is at `fs / factor`, the hold rate itself. A zero-order hold puts
images of the signal at every multiple of its rate, and the first one lands there.

Which means the filter in front could never have removed it. Those images do not exist
until the hold creates them. Decimation needs an anti-alias filter **before** and a
reconstruction filter **after**, and I had built only the first half. A real sampler or
BBD reconstructs on the way out; in a feedback loop it matters more than in a real
device, because without it every pass adds another set of images to the ones already
circulating.

With the matching 4th-order reconstruction filter after the hold, at the preset's 3.03:

```
  peak above 4 kHz     before            after
  frequency            15404 Hz          4963 Hz
  level                -104.0 dB         -125.0 dB
  relative to tail      -32.0 dB          -52.6 dB
```

20.6 dB quieter, and what remains has dropped out of the whistle region into the band
where quantisation noise legitimately lives. Measured directly as a unit test, the
hold-rate image now sits 70–77 dB below the signal across every factor.

**A test had to be retired for the right reason.** `the_hold_holds_for_as_long_as_it_says`
counted runs of equal samples at the output, and reconstruction smooths the staircase
away — exactly as it does in a real sampler. The hold still holds; it is simply no longer
visible there. Replaced with a test of the consequence that is observable and matters
more: the image at the hold rate is gone.

### Powers of two, for a reason other than the one I expected

The ticket said restricting line counts to 1, 2, 4, 8, 16 would "remove a class of
uneven-division bugs at the source", citing the ring pan skew. Investigating it first
showed that justification does not hold: `effective_groups` already guarantees the group
count divides the line count, by reducing the request until it does, so uneven division
never reaches the pan maths at all.

The real benefit is that *reduction*. It is silent. Six lines with four rings gives you
**three** rings, and the control says four. With both counts powers of two, every request
a user can express is one the network can honour exactly, and there is a test that says
so across every density, ceiling and ring count.

Two halves were needed, and the enum was the less important one. The density spine snapped
its own count to the nearest **even** number, so it produced 6, 10, 12 and 14 regardless
of what the enum offered. It snaps to a power of two now, rounded in **log** space —
4 to 8 is the same kind of change as 8 to 16, so nearest-by-ratio is the honest nearest,
and rounding the count before snapping would have biased every choice downward.

`set_max_lines` floors an awkward ceiling to a power of two rather than accepting it and
quietly breaking the invariant.

### Three wrong answers about one pan skew

Reported from the Circulating preset: raising the ring count pushes the image right.

**The first fix was for a bug that cannot happen.** I wrote a test that called `ring_pan`
with a raw group count, found 8 lines in 3 rings leaving a mean pan of +0.25, and fixed
it. But `effective_groups` reduces 3 to 2 before anything sees it, so the state I
"fixed" is unreachable. The test bypassed the clamp and was therefore testing arithmetic
nobody runs — the same mistake, in a new place, as the test that repeated the member-count
formula. Driven through the real path, the mean pan was already zero.

**The mean was the wrong statistic anyway.** It is zero for any sensible pattern. What
matters is the running sum as the walk proceeds, because the walk *decays* and whatever
it visits first is loudest. Rendering the impulse response and measuring stereo energy
found the symptom immediately: **+0.498 right-heavy** with input focus.

The cause is one character. `cos(0) = +1`, so every ring's first member sits hard right —
and with input focus that is precisely where the energy enters.

Three attempts, measured rather than reasoned:

```
  rings    cosine    sine    star polygon    sine + per-ring rotation
      1    +0.405   +0.234         +0.274                      +0.064
      2    +0.305   +0.128         +0.305                      +0.128
      4    +0.224   +0.224         +0.224                      +0.224
```

Sine starts the circuit centred, which fixes where the input lands. The star polygon —
stepping around the circle by roughly half its size, so consecutive stops alternate sides
— was meant to fix the sweep being lopsided under decay, and made things *worse*, because
it put position 0 back at `cos(0)`. Rotating each ring by its own index is what fixed the
single-ring case: without it every ring begins at the same pan.

**What is still not fixed, and why it may not be fixable here.** Four rings over eight
lines gives two members each, and a ring of two has only two positions: opposite each
other. One of them holds line 0, input focus sends everything to line 0, and the image
leans that way. No pan pattern avoids this; it is a consequence of concentrating all the
input on one line of a two-position ring. Either input focus should spread across ring
entry points, or rings of two should be left to ping-pong, which is what they already
are. Ticketed rather than guessed at.

### One spine became three, so the first one got a name

`Spine` was the density macro, and for a long time "the spine" meant that and nothing
else. Then the tone macro arrived with the same shape, and then the character spine, and
the bare word stopped identifying anything. The collision was already in the code before
it was noticed in the prose: the plugin's `process` had

```rust
let spine = CharacterSpine::new(...);   // line 1170
...
let spine = DensitySpine::new(...);     // line 1202, shadowing the first
```

two different spines, same name, same function.

So the module is `density` and the type is `DensitySpine`, parallel with
`character::CharacterSpine`. `Density` alone was the obvious shorter choice and is wrong,
because the type already has a `density()` method and `Density::density()` reads like a
mistake. The suffix is doing real work: it says this is one spine among several, named
for what it drives.

The local variables moved to `density_spine` rather than `density`, because six files
already use `density` for the scalar the spine is *set from*, and those two meanings a
line apart is how the original confusion started. `--spine-sweep` became
`--density-sweep` for the same reason.

What deliberately did not change: prose that says "the spine" where the surrounding
paragraph has already established which one. A blanket substitution would have been
wrong in at least one place — the character section's "the flavour decides what the spine
drives" is about the character spine, and renaming it to "density spine" would have made
a correct sentence false. The ambiguity was worth fixing; mechanical uniformity was not
the way to fix it.

### Three UI faults, one of them invisible to every test here

**Tofu.** After the nice-plug move the editor rendered every glyph as a box: layout
perfect, sliders and toggles in place, no text. egui 0.37 has `default = []` — an empty
default feature set — and the font data lives behind an opt-in `default_fonts`.
nice-plug-egui takes egui with `default-features = false`, so nothing in the graph turned
fonts on, and adding plain `egui = "0.37"` during the migration fixed nothing, because
enabling an empty default set enables nothing. It compiled clean and ran clean.

No test in this project renders a glyph, so nothing here could have caught it.

**Too small.** The height is computed from a row count, and the count was for the third
column. Two micropitch rows landed there and the constant stayed at 13, leaving the window
52 pixels short. This figure has now been wrong twice for the same reason — tempo sync put
the Modulation heading off the bottom once before. The count is one `awk` line over the
file; the lesson is to run it rather than reason about which column grew.

**Unreadable.** The explanatory text used egui's `.small().weak()`, which is about 9 pt at
roughly 45 % of the text colour — grey on grey. Those defaults suit a desktop application
read up close, not a plugin window across a desk. Secondary text now keeps the full text
colour and separates itself by size alone.

And a fourth thing that made the second one worse: the window was not resizable. The
adapter defaults to `ResizeHint::NON_RESIZABLE` to match the old fixed-size behaviour,
which was carried over unexamined during the migration. A default size that is slightly
wrong is a nuisance; a default size that is wrong and cannot be dragged is a fault. It
asks for `ResizeHint::resizable()` now.

### Off nih-plug, onto nice-plug

The project built on [nih-plug](https://github.com/robbert-vdh/nih-plug) via an unpinned
git dependency — no version, no tag, whatever `main` happened to be that day. nih-plug has
gone quiet, and [nice-plug](https://codeberg.org/RustAudio/nice-plug) is the community fork
that carried on from it: 2,552 commits, thirteen releases, and published to crates.io,
which means the dependency is now a *version* rather than a moving branch. That alone was
worth the move.

The rename was the easy half — five identifiers across six files:

```
  nih_plug -> nice_plug          nih_export_clap! -> nice_export_clap!
  nih_plug_egui -> nice_plug_egui    nih_export_vst3! -> nice_export_vst3!
  nih_plug_xtask -> nice_plug_xtask
```

The other half was four API changes, all documented in the fork's changelog, which is
explicitly kept as a list of breaking changes and is why this took an afternoon rather
than a week:

* **`Plugin::initialize()` is now `activate()`**, and `InitContext` is `ActivateContext`.
* **The editor is an associated type.** `Plugin::editor()` returns `Option<Self::Editor>`
  instead of `Option<Box<dyn Editor>>`, so there is a `type Editor = EguiEditor<LabApp>`
  on the impl and no trait object anywhere.
* **The egui adapter's two closures became a trait.** `create_egui_editor` used to take a
  build closure and an update closure, and handed the update one a fresh `ParamSetter`
  every frame. It now takes a value implementing `NiceEguiApp`, whose `build` receives the
  `GuiContext` *once* and whose `ui` receives none — so the app holds the context and makes
  a setter from it when it draws. `EguiState` is `EguiEditorState`, and `ResizableWindow`
  takes the `Ui` it is given rather than a context and a state.
* **No more free repainting.** The adapter used to redraw every frame regardless; now a
  `RepaintNotifier` asks for one and host-side parameter changes arrive on a poll timer.
  An idle editor no longer burns a core redrawing an unchanged window.

Two things the move cost. `egui` is no longer re-exported from the adapter's root, so it
is a direct dependency pinned to the adapter's own 0.37 — mismatch it and they are two
different crates with confusingly identical type names. And `Arc<EguiEditorState>` is no
longer a `PersistentField`, because the framework deliberately stopped saving window size
with preset state, so the `#[persist = "editor-state"]` had to go. That is a real loss of
a small nicety, not an oversight, and it fails to compile rather than silently doing
nothing — which is the right way round.

140 tests passed unchanged through all of it, which is the whole argument for having had
them: not one of them touches the framework, so they kept their meaning while everything
around them was renamed.

One thing worth knowing separately. Codeberg has restricted LLM-generated content
platform-wide, and nice-plug inherits the RustAudio community's AI policy. That governs
*contributing to* nice-plug — depending on it is unaffected — but given how much of this
project was written with an LLM, it is the kind of thing to establish before filing a
patch upstream rather than after.

### Four editor primitives, not one

`nice_plug_egui` ships only `ParamSlider`, and for a long time every control here was one.
That is fine for the thirty-odd continuous parameters and wrong for everything else: a
bool rendered as a full-width draggable track with "On" written in it, looking exactly
like the ranges either side of it, and an enum either hid its options behind a drag or
wrapped into a stack of buttons. Range took four rows for four options, Channel Mode four,
Mix Topology three, and the thirteen tempo divisions had been left as sliders precisely
because thirteen buttons wrapped into five rows and pushed the Modulation section off the
bottom of the window.

So the rule is now by what the parameter *is*:

| primitive | for | why |
| --- | --- | --- |
| `row` | continuous | a slider, where dragging is the point |
| `toggle` | bools | a switch: two states should not look like a range |
| `choice` | enums with exactly two options | seeing both beats opening a list |
| `dropdown` | enums with three or more | one row at any count |

Five toggles, seven drop-downs, one segmented pair. All four do the host's
begin/set/end gesture calls, so automation and host-side recording work for every
control, painted or not — that plumbing was the only thing `ParamSlider` was really
buying, and it is a handful of lines.

The drop-downs paid for the three delay rows added by the character work and then some:
the tallest column is 13 rows over 5 headings, counted by script rather than by eye,
because every previous guess at that number stopped being true the moment a row was
added.

Knobs are deliberately not here. `ParamSlider` already gets double-click reset, shift for
fine adjustment, click-to-type and correct gestures right, and a hand-rolled knob would
have to re-earn all four before it was worth anything; the layout problem was the
selectors, and the drop-downs solved it.

### Character blocks, and why placement is the design

Drive, bit reduction and sample-rate reduction, plus a bucket-brigade clock coupling.
Every one of them could sit after the delay instead of inside its feedback loop, and the
placement turns out to matter more than the block.

The strongest case is quantisation, which the design document argued from the start: an
output quantiser adds a fixed-size error to a shrinking signal, so its noise is constant,
while quantising *inside* the loop writes each pass's error into the delay where it is
read back, re-quantised and added to the next one. Measured, at 8 bits and 0.8 feedback:

```
  repeat   in-loop noise   post noise
       1         0.000e0     1.188e-2
       2        7.838e-3     1.210e-2
       3        1.183e-2     1.208e-2
       4        1.445e-2     1.175e-2
       5        1.543e-2     1.219e-2
       6        1.631e-2     1.220e-2
  ramp 2 to 6: in-loop +3.18 dB, post +0.04 dB
```

Post is flat to 0.04 dB. In-loop climbs 3.18 dB and is still heading for the 1/(1 − g²)
plateau the theory predicts. The first repeat is also *bit-for-bit clean* in the loop,
because it never enters the feedback path — a structural difference, not a shade, and the
reason the comparison has to start at repeat two or the ramp is infinite.

**A limit cycle, found by the test written to look for one.** The quantiser rounded at
first, and at 4 bits with 0.9 feedback a tail sat at 0.1125 forever. One step fed back at
gain *g* lands on *g*·step, which rounds back to a whole step for any g ≥ 0.5 — a fixed
point, and an audio loop that never dies. Truncating toward zero gives a deadband a full
step wide instead, so the tail stops. It is also what fixed-point hardware of the era
actually did, so it is the more faithful choice as well as the stable one. The cost is
honest: at 8 bits the deadband is −42 dBFS, and at 4 bits it is −18, where quiet material
simply stops. That is what 4 bits is.

**The saturator's ceiling was wrong, and only measuring caught it.** `tanh(g·x)/g` has
unity small-signal gain, which is what the decay time needs — but its output ceiling is
`1/g`, so at a drive of 12 nothing in the loop could exceed 0.083 and the echo was crushed
rather than driven. The fix is a threshold saturator: linear below a threshold that drive
lowers, compressing above it, ceiling always exactly 1. At full drive the threshold reaches
zero and the shaper is plain `tanh`, which is the natural limit of the family.

**In-loop saturation earns feedback past unity.** The loop had always been clamped below 1,
because a linear loop at unity never decays and above it diverges. A nonlinearity *inside*
the path cuts the loop gain it is inside as level rises, so the loop finds a level and sits
there — which is exactly what a tape delay does when its repeats are pushed. The feedback
range now goes to 1.5, and the engine holds anything above 0.995 back down unless an
in-loop saturator is active:

```
  feedback   in-loop peak   post peak
      0.90          0.800       0.686
      1.00          0.800       0.686
      1.10          0.800       0.686
      1.30          1.044       0.686
      1.50          1.338       0.686
```

Over six seconds of 150 ms repeats a linear loop at 1.5 would reach about 1e7. It reaches
1.338. The post column stops moving because that case is still held at 0.995 — the clamp
doing its job, not a runaway being survived.

**One claim here was wrong and is worth recording.** The first version of this section, and
the doc comment above the blocks, said in-loop saturation makes distortion *grow* as the
echo dies. It does the opposite: a compressive shaper distorts in proportion to level, so a
decaying echo passes through it more linearly each repeat, and the measured figure fell
from 0.435 to 0.340 over six repeats. The function was called
`tape_distortion_grows_with_each_repeat` and printed a table contradicting its own name.
What in-loop placement actually buys for a saturator is the bounded loop above, not more
distortion.

**The bucket brigade is the one whose signature is a coupling.** A BBD is a clocked analog
shift register, so the delay time *is* the clock, and the anti-alias filters have to track
it. Taking a 4096-stage device, the cutoff is `1024 / delay_seconds`:

```
  delay    cutoff asked   HF share, coupling off   on
   50 ms       20000 Hz                   0.1955   0.4211
  100 ms       10240 Hz                   0.1955   0.2292
  200 ms        5120 Hz                   0.1955   0.0884
  400 ms        2560 Hz                   0.1964   0.0296
```

Off, the reading does not move, because damping is a static setting. On, brightness falls
fourteenfold across the range — which is why long BBD echoes are famously murky and short
ones are not, and why no static filter reproduces it.

That table took two attempts to read correctly. The first split the spectrum at 1 kHz,
where almost all the energy sits above the split, and reported 0.918 for everything; the
second averaged over the whole buffer, where the unfiltered first tap dominates, and
reported 0.50 for everything. The damping is in the feedback path, so the figure has to be
taken from several repeats in.

### Analog, tape and digital are not points on a line

This project opened by asking whether they could be — one `Character` axis, the way
`Density` walks from a clean delay to a cloud. Building the blocks answered it, and the
answer is no.

Density works as an axis because its endpoints differ in *degree*: a cloud is a delay with
more of the same things. These three differ in *kind*. A bucket-brigade delay has no
quantiser, because it is analog. A digital rack has no clock-coupled filter sweeping with
the delay time, because its sample rate is fixed. Tape has neither, and has wow that
neither has. An axis forced through all three would spend its middle in states no device
has occupied — eight-bit bucket brigades — and the midpoint of a line between two
characters is not a third character, it is the absence of both.

So the shape is **a flavour and an amount**: one discrete choice of which blocks apply, one
continuous axis of how much. The amount is the character spine, fitted and asserted at its
endpoints like the density and tone spines before it; the flavour decides what that
spine drives. At
amount 0 every flavour is clean, which is the one point they genuinely share. There is a
test asserting each flavour touches only the blocks its medium has, so if they ever blur
into each other the discrete dimension has stopped earning its place and will say so.

### Modulating the matrix instead of the delays

Delay modulation works by moving a read position, which resamples, which is why it shifts
pitch. The mixing matrix is orthogonal at **every** setting of its axis — that is the
property the scatter and ring controls were built to have — so moving *that* rotates the
state vector without changing its length, and recombines the same samples in changing
proportions rather than resampling them. Stationary modes break up with no frequency
modulation at all.

Measured on a settled 4 kHz tone, since an LTI reverb returns a steady tone and only
time-variation can disturb it. Period spread is pitch wobble; envelope spread is the
movement actually wanted:

```
  modulation                  pitch(cents)   envelope(%)   cents per %
  none                               0.04          0.00            -
  delay 0.5 ms @ 0.7 Hz             59.68         26.19         2.28
  delay 1.5 ms @ 0.7 Hz            148.38         12.44        11.93
  matrix 0.10 @ 0.11 Hz              0.36          1.48         0.24
  matrix 0.25 @ 0.11 Hz              0.55          6.68         0.082
  matrix 0.25 @ 0.50 Hz              1.21          4.43         0.27
```

Per unit of movement, matrix modulation costs about **28 times less pitch**. The backlog
called this the most promising of the three and it was right.

**Losslessness, tested properly.** A tone's steady level *does* move — up to 0.7 dB — and
that is not a leak: a tone's level depends on how its frequency lands among the network's
modes, and moving the matrix moves them. The fitted T60 drifts a few per cent for the same
reason, a straight-line fit reacting to a changed decay shape, and the unmodulated case is
already 8.5 % off the requested figure. Energy is the direct test, and it holds:

```
  depth 0.25   +0.01 dB      depth 0.50   +0.04 dB      depth 1.00   +0.08 dB
```

There is a test asserting that across all three topologies at four depth-and-rate
combinations, because the guarantee is the whole reason this is safe to move quickly.

**One real bug, found only by measuring.** Centring a swing of `depth` inside a 0..=1 axis
needs `clamp(depth, 1 - depth)`, whose bounds invert above 0.5 — so full depth panicked on
the audio thread. Half the axis is the most a symmetric swing can use, so the control keeps
its full travel and maps onto that. The test sweeps to depth 1.0 for exactly this reason.

### Freeze

Infinite hold: the loop's losses are bypassed and the input stops entering. Bypassed
rather than set to unity, which matters — the decay gain is an exponential in each line's
own loop length, so no T60 makes every line exactly 1.0 at once, and the damping one-pole
and bass shelf would still take their cut at a gain of 1.

It is nearly free because the mixing matrix is orthogonal: unity gains, lossless allpasses
and an orthogonal mix preserve the state's energy. Two things besides the gains needed
dealing with, and measurement found both.

```
  size 1.00 (integer reads)    +0.06 dB over 60 s
  size 0.73 (fractional)       -5.82 dB over 60 s   <- before
  size 0.73 (fractional)       -0.01 dB over 60 s   <- after
```

A fractional read position is a linear interpolation, which low-passes slightly, and a
feedback loop applies that on every pass. At `size == 1.0` the delays are exact primes so
every read is at an integer position and the interpolator never runs — hence the clean
first row. Elsewhere it cost nearly 6 dB a minute. So while frozen the modulation is
stopped and the read positions are rounded to whole samples: that moves each line by at
most half a sample out of some thousands, under a cent, once, as freeze engages. The hold
is then flat to 0.01 dB over a minute at any size.

### One control for decay colour

Damping, Bass Multiply and Bass Crossover are gone. They were not independent and reading
them individually told you little: between them they answer one question, which is whether
the tail darkens and whether the bottom hangs over. **Tone** is that question, warm at 0
and even at 1, built as `dsp_core::tone::Tone` in the same shape as the density spine.

```
  tone    loop damping   bass multiply   crossover
  0.00         7 000 Hz          1.80x      240 Hz
  0.17         8 219 Hz          1.60x      267 Hz
  0.50        11 225 Hz          1.27x      329 Hz
  1.00        18 000 Hz          0.90x      450 Hz
```

Every leg is geometric, because all three are ratios: a factor matters and an offset does
not. The curve is fitted through what the presets already asked for, so the landmarks keep
their character — the same principle that had the density spine pass through the regions.
Cathedral wanted bass multiply 1.6 with a 300 Hz crossover, and tone 0.17 gives 1.60 and
267 Hz. There is a test asserting that fit, so changing the curve cannot quietly drag
Cathedral off it.

**The warm end stops at 7 kHz, and that is the point of the design.** Loop damping is how
a tail comes to throb, so the macro will not go below the safe band; a test asserts it
across the whole sweep, because if that ever fails the throbbing reports come back.
Brightness is left to the post low-pass, which darkens the timbre without narrowing the
band that is still decaying. Two genuinely different jobs, which is why they stay two
controls — the macro shapes how decay varies with frequency, the post filter shapes how
the result sounds.

That split also fixed the presets that had been reaching into the throbby band for their
darkness. Hall was damping at 4 kHz and Chamber at 5 kHz, and both now take their darkness
outside the loop:

```
  preset   T60   before            after             throb before  after
  Hall     2.6   4000 Hz / open    8864 Hz / 6000      21.3 %      16.4 %
  Chamber  1.5   5000 Hz / open   10213 Hz / 8000      36.6 %      30.6 %
  Room     0.9   6000 Hz / open   11225 Hz / 11000       n/a        n/a
```

Room's tail is shorter than the measure's window — detrending needs about a second of
tail — so the tool reports `n/a` rather than a number it cannot stand behind. The absolute
figures are also not comparable *between* presets, since a shorter tail gives fewer frames
to average over; only the before-and-after within one preset means anything here.

What this costs is honest: a preset can no longer ask for dark decay *and* neutral bass,
because one knob cannot hold two independent answers. Neutral bass now sits near tone 0.85,
which is also bright. That is the price of the collapse, and it was the right trade because
the three controls were not being used as three.

### The tail throbs because of in-loop damping, not modulation

A report of the Cathedral preset sounding like "a throbbing dark decay" and "a suppressed
metallic ringdown" rather than a smooth wash. Neither existing measure could see it: the
`ringing` metric asks whether some *frequencies* ring longer, and it reported the network
already as smooth as ideal noise. Throbbing is the tail's *level* wobbling over time,
which needs its own measure — short-window RMS, the decay trend removed by a running
median in the log domain, then the spread of what is left. That is `--bin throb`.

The first suspect was my own change. Raising the modulation cap twenty-fold, combined with
a feedback loop that re-applies the read offset on every pass, should compound the pitch
deviation over the ~36 recirculations of a six-second tail. **It does not:**

```
  depth(ms)   throb%          rate(Hz)   throb%
     0.0000     17.3              0.07     18.1
     0.0375     17.5              0.20     17.7
     0.1500     17.8              0.70     17.4
     0.3500     17.0              2.00     19.0
     0.5000     17.4              5.00     18.3
     1.0000     17.0
```

Flat from zero depth to a millimetre of it, and flat across two decades of rate. The
compounding hypothesis is wrong **for the envelope** — and that qualifier was not
in the first version of this paragraph, which claimed it was simply wrong. It is
not. Compounding is real and large; it just does not act on the envelope. Measured
later, on pitch, where it does act: 0.5 ms of delay modulation produces **59.7
cents** of pitch spread in a three-second tail, against the 3.8 cents a single pass
predicts. Fifteen times over, from exactly the mechanism proposed here. So the
argument for raising the modulation cap twenty-fold was built on a single-pass
figure that understates the real cost badly, and the default is now 0.15 ms.
See the matrix-modulation section below.

Mode density was the other obvious suspect and it is also wrong: at size 2.0 the network
holds 2.685 s of delay, so Jot's criterion covers T60 up to 17.9 s, and Cathedral asks for
6 s with sixteen lines. There is margin.

**In-loop damping is the cause**, monotonically:

```
  damping(Hz)   throb%
         2500     17.3
         5000     13.5
         9000     10.7
        18000      7.4
```

The reason is statistical rather than a defect. Damping inside the loop shortens the HF
decay, so what is still decaying after a second is narrowband — and a narrowband signal's
envelope fluctuates far more than a broadband one, because a 20 ms window of it contains
far fewer independent samples. The throb is the Rayleigh envelope of a narrow band. (The
"ideal" reference in the tool is broadband, so it overstates the absolute gap; the
*trend* is what the tool is for, and the trend is solid.)

That points at a fix, because darkness has two places it can live. In-loop damping
shortens the HF decay and narrows the surviving band. A post filter darkens the timbre
and leaves the decaying band as wide as it was. Same darkness, less throb:

```
  in-loop   post-LP    throb%   HF share
     2500      none      17.0    0.719
     5000      2500      13.8    0.508
     9000      2200      12.1    0.514
    14000      1800      11.5    0.493
```

The post-filtered versions are *darker* by HF share and throb a third less. Cathedral now
runs mild in-loop damping at 9 kHz with a 2.2 kHz post low-pass, and measures **10.6 %
against the 17.0 % it shipped with**. The principle generalises: **damp gently in the
loop, darken outside it.**

**Cloud** is the same space held far longer — which is what the regions module already
called it, "a landmark plus a deviation" rather than a region of its own. At T60 14 s it
measures 10.2 %, no worse than Cathedral at 6 s, because Jot is satisfied and the loop
damping is mild. 20 s would need 3.0 s of delay against the 2.685 s available, so the
ceiling here is the network rather than the knob.

### Rings

**Mix Topology** splits the lines into independent rings. Energy walks each ring and never
crosses between them, so the network becomes that many separate reverbs sharing one input.
One ring is the old ping-pong, bit for bit. The group count must divide the line count, so
a request that does not is taken down to the nearest divisor.

The expectation was that more rings would mean fewer paths and so a sparser tail. That is
measurably false — density is flat at every group count, and sixteen groups of one line
(sixteen parallel combs, no inter-line mixing at all) measures the same as one mixed ring
of sixteen. **Echo density is made by the per-line allpasses, not by the mixer.**

What the ring count changes is the stereo image, and not in the obvious direction:

| groups | lines/ring | L/R correlation |
| --- | --- | --- |
| 1 | 16 | +0.355 (widest) |
| 2 | 8 | +0.479 |
| 4 | 4 | +0.517 |
| 8 | 2 | +0.596 (narrowest) |

One ring of sixteen is widest because each path walks all sixteen pan positions in turn,
so a single echo sweeps the field. Eight rings of two are narrowest because each path only
oscillates between two fixed pans, so the imaging is static. Rings are a spatial control,
not a density one.

### Ring Separation, and a dual-mono tail that is actually dual

Independent rings are only half of what two separate reverbs need. The other half is that
each ring has to occupy its own place in the stereo field, and the input has to reach the
right one. **Ring Separation** does the first: at 0 pan alternates by line index as before,
so every ring spans the whole field; at 100 % every line in a ring shares one pan, and the
rings are spread evenly left to right. Two rings means hard left and hard right.

The input side needed no new control. `set_input_stereo` already places the input across
the lines by their pan, so once a ring's lines all sit at -1 the left channel reaches that
ring and only that ring. Independent rings, plus pans that follow the rings, plus input
placed by pan, is two separate reverbs assembled from parts that already existed.

Two measurements had to be fixed before that was true, and both were found by the test
rather than by reading the code.

**The side path was not diffused.** Side energy was injected raw while the mid went
through the input allpasses, on the earlier reasoning that side is small next to mid and
the network diffuses anyway. That is fine for *placing* a diffuse tail and wrong for
*isolating* one: the mid is smeared in time and the side is not, so `mid - side` cannot
cancel. A left input bled into the right ring at **-4.4 dB**. The side now runs through an
identical second chain, so a hard-panned input has mid and side equal going in and still
equal coming out, and cancellation is exact — **below -120 dB**. Four extra allpasses
outside the loop, against thirty-two inside it.

**The rings were contiguous, so they were not matched.** Blocks of lines put every short
delay in one ring and every long delay in the other, making them audibly different
reverbs — one side measured **1.69x** the other's level. Rings are now strided, which is
just the shift-by-`groups` permutation and one line of code, so each ring gets the same
spread of delay lengths. The two sides now match to within **5 %**:

```
  left input  -> L 0.5819  R 0.0000   bleed -120.0 dB
  right input -> L 0.0000  R 0.5541   bleed -120.0 dB
```

Dual Mono forces separation fully on, for the same reason it forces the delay's cross-feed
off: the mode is a promise about independence. One narrow caveat remains, and it is in the
doc comment too — under **Scatter** there is one group by definition, so separation has
nothing to act on and the sides still share a mixing matrix. Dual Mono wants a ring
topology selected to mean what it says, which is why the Dual Mono Delay preset chooses
two rings itself.

### The tail was never short of diffusion

Reports of the reverbs sounding ringy led to measuring whether the per-line allpasses were
doing enough. They are, and the measurement says so clearly — but only after a first
attempt that measured nothing at all, which is worth recording.

That attempt compared T60 in sixth-octave *steps* using `octave_band`, which filters an
octave *wide*. Adjacent bands were therefore almost the same signal, so comparing each
with its neighbours' median returned 0.0 % roughness at every setting tried, including
ones that should obviously have differed. **Resolution comes from the filter's bandwidth,
not from how finely the centre frequency is stepped.**

Rebuilt with Q=30 bands, late-tail energy from 0.3 to 1.5 s, and the smooth damping tilt
divided out by a running median so only departures from the local trend count. Then
calibrated against an ideally diffuse reference — exponentially decaying Gaussian noise,
the same calibration the echo-density measure uses:

```
  ideal diffuse tail                       spread 29.6 %   worst peak 199 %
  the network as shipped                   spread 29.9 %   worst peak 232 %
```

**Statistically indistinguishable from ideal.** Sweeping line diffusion from 0.30 to 0.80
and modulation from 0 to 1.5 ms moved it between 27 % and 41 % with no trend at all, which
is what you would expect from a measure already at its noise floor. More allpassing will
not help, and the ~30 % spread is the natural fluctuation of a diffuse random field in
narrow bands rather than evidence of ringing.

What the measure cannot see is *time* variation, and that is where the real problem was.
Modulation depth was capped at 0.0375 ms on the stated reasoning that more "stops being
shimmer and starts being vibrato". Peak pitch deviation is `2*pi*rate*depth`, so at the
0.7 Hz rate in use:

| depth | samples at 48 kHz | peak deviation |
| --- | --- | --- |
| 0.0375 ms | 1.8 | 0.29 cents |
| 0.5 ms | 24 | 3.8 cents |
| 1.5 ms | 72 | 11.4 cents |

0.29 cents cannot be heard even in direct comparison, so the modulation was doing nothing
whatsoever; vibrato does not begin until well past 11 cents. The cap was conservative by a
factor of twenty on reasoning that did not survive arithmetic. A static tail is heard as
ringing even when it is spectrally smooth, which fits the report exactly.

The cap is now 0.5 ms, and **Reverb Mod Depth** and **Reverb Mod Rate** are exposed —
retiring the hardcoded 0.7 Hz rate as well. Since the effect is temporal and no spectral
measure can judge it, that call belongs to ears, so it has to be reachable. Run the
measurement with:

```powershell
cargo run --release -p dsp-measure --bin ringing
cargo run --release -p dsp-measure --bin throb
cargo run --release -p dsp-measure --bin matrixmod
cargo run --release -p dsp-measure --bin character
cargo run --release -p dsp-measure --bin cents
cargo run --release -p dsp-measure --bin groupdelay
cargo run --release -p dsp-measure --bin ridge
cargo run --release -p dsp-measure --bin ringpan
cargo run --release -p dsp-measure --bin lofi
cargo run --release -p dsp-measure --bin diffusers
cargo run --release -p dsp-measure --bin gate
cargo run --release -p dsp-measure --bin matvec
```


### The density spine, as measured

Moved here when the design document was retired: this sweep is what tuned the staging, and
the three defects it exposed are the argument for building the echo-density estimator
*before* drawing the curve rather than after. Regenerated on the way in, because the
document's copy had gone stale — its line counts were the pre-R11 even numbers and its
mixing times were up to three times the current ones. Regenerate with
`cargo run --release -p dsp-measure -- --density-sweep --t60 2.0`. NED is normalised
echo density, where 1.0 is statistically indistinguishable from noise.

```
  dens  lines  scat  ldiff  idiff   pan     30-100ms 100-300ms  300-800ms   mix    T60
  0.00      1  0.00  0.000  0.000  0.30      0.004     0.021      0.032      -   1.70
  0.10      4  0.13  0.000  0.000  0.30      0.020     0.059      0.086      -   1.67
  0.20      8  0.31  0.000  0.000  0.40      0.030     0.170      0.339      -   1.72
  0.30      8  0.47  0.100  0.000  0.50      0.097     0.433      0.882    352ms   1.74
  0.40      8  0.61  0.187  0.054  0.60      0.141     0.559      0.954    388ms   1.72
  0.50      8  0.75  0.269  0.162  0.70      0.273     0.619      0.984    368ms   1.69
  0.60     16  0.87  0.348  0.269  0.80      0.491     0.826      0.993    222ms   1.74
  0.70     16  1.00  0.426  0.377  0.90      0.720     0.925      0.991    258ms   1.72
  0.80     16  1.00  0.502  0.485  1.00      0.818     0.957      0.999    272ms   1.71
  0.90     16  1.00  0.576  0.592  1.00      0.947     0.986      0.997     58ms   1.72
  1.00     16  1.00  0.650  0.700  1.00      0.949     0.993      1.010     58ms   1.77
```

Three things it checks. Mid-tail density rises monotonically, 0.021 to 0.993, with no
reversal, because a macro that goes backwards anywhere is worse than no macro. T60 stays
within 1.67–1.77 s of a 2.0 s request across the whole travel, which is the decay
independence the design rests on. And mixing time falls from never-reached to 58 ms, the
perceptual version of the same story. The early window staying low until about density 0.5
is deliberate — sparse early reflections are what make the bottom of the range read as
discrete taps rather than as a short reverb.

**Three bugs, none of which the ear or the tests caught.**

*Echo density is scale-invariant.* It compares a window's samples against that same
window's standard deviation, so a window holding nothing but the DC blocker's −66 dB
settling tail still reports a density — the shape of the artefact, not its size. A single
delay line measured 0.955, "fully diffuse", at 300 ms. Fixed with a validity floor
referenced to the impulse response peak, and by averaging over a range rather than
sampling one window.

*Settings were silently discarded by `prepare`.* `capture_ir` calls `prepare`, which
reconstructs the input diffusers, and `Fdn` had no field to restore input diffusion from —
so it snapped back to its construction value of 0.7 every time. Every `idiff` reading in
the first sweep was wrong: the column said 0.000 while the real value was 0.7, which made
the clean end of the spine measure as diffuse. It would have hit the plugin too, on any
host that calls `initialize` after restoring parameters. A test now asserts every setting
survives a second `prepare`.

*An allpass with `g = 0` is a pure delay, not a no-op.* Zero diffusion still charged every
line its full diffuser delay, so the clean end of the spine arrived about 110 ms late.
Diffuser delays now scale with the amount and a zero-gain allpass is bypassed outright.
R24 later found the step that fix left either side of the bypass in the *input* chain, so
this lesson needed learning twice.

### A name has to be earned

Also from the retired design document. Defining the regions by measurement is what makes
the naming falsifiable: if two landmarks produce the same echo density and mixing time
they are one region with two names, and saying otherwise misleads. `--regions` measures
every landmark **at the same decay**, so the comparison isolates what a region actually
decides.

```
  region      dens  size  brgt   sugg     NED early   mid   late     hf    mix     T60
  Slapback   0.00  0.50   8000    0.2      0.019  0.033  0.045  0.619      -   1.77
  Plex       0.22  1.00   6000    0.9      0.068  0.277  0.671  0.688   572ms   1.87
  Bloom      0.40  1.20   7000    1.2      0.215  0.580  0.955  0.681   402ms   1.85
  Ambience   0.55  0.60   9000    0.3      0.598  0.952  1.011  0.692   138ms   1.82
  Room       0.68  0.80   6000    0.8      0.769  0.959  1.002  0.658   188ms   1.79
  Chamber    0.80  1.10   5000    1.5      0.875  0.974  0.990  0.672    78ms   1.81
  Plate      0.97  0.70   9500    2.2      0.959  1.012  0.989  0.715   132ms   1.82
  Hall       0.85  1.60   4000    2.6      0.741  0.983  0.997  0.659   132ms   1.86
  Cathedral  0.95  2.00   2500    6.0      0.720  0.997  1.011  0.577    92ms   1.93

    Room and Hall are too close: d_early 0.028, d_mid 0.024, d_mix 55 ms, d_bright 0.001
```

Also regenerated rather than copied, and here the difference matters more than it did for
the sweep: the retired document had Plate at 72 ms and Hall at 412 ms, and those are the
same two figures R52 went looking for and could not reproduce. The third axis is also no
longer in-loop damping but effective brightness, per ADR-0024, which is why the column says
`brgt` and an `hf` share sits beside it.

Mixing time replaces decay as the second discriminator and is the right one: it measures
how fast a space becomes diffuse, which is structural, and unlike decay it is not a user
setting. A `-` means there was nothing valid to measure, not a measured zero — only
Slapback, which never mixes at all.

**The Plate and Hall rows were once the useful result, and are now the cautionary one.**
They were read as a factor of two apart at identical decay — the difference being density,
size and brightness rather than decay, which is the measured reason choosing between
"plate" and "hall" from a decay knob never worked. The conclusion stands and the evidence
for it does not: across four mode layouts those two rows read 67/107, 132/132, 92/87 and
82/112 ms, so the gap closes to nothing and the order reverses. The separation that
survives averaging is the far one, Plex against Chamber, and that is what the README now
quotes. See the modulation-depth entry below for how this came to light, and R64 for the
fix. Plate still sits at high density, bright and *small* where Hall is large and dark;
that part was never a single capture.

**Two names the tests deleted.** *Cloud* was defined at density 1.0, size 1.8, damping
3500 Hz and a 12 s decay and looked like a landmark. Strip the decay, which is not part of
a region's identity, and its centre falls inside Cathedral at a distance of 0.78. A cloud
is Cathedral held for a long time: a landmark plus a deviation, which is how this design is
meant to express it. Note what happened — the principle that decay is independent did not
merely tidy the API, it deleted a region. *Ambience* survived, but only as a structure:
moderately dense, small, bright. Its characteristic shortness is a decay choice, which is
why its 0.3 s sits in the `sugg` column rather than in its coordinate.

**Bloom, which the coverage test found.** The table began with a test asserting no gap
wider than 0.30 along the density axis. It failed: nothing lay between Plex at 0.22 and
Ambience at 0.55, a third of the macro's travel with no name. That stretch is exactly the
"plex or multi-delay region between delay and reverb" that prompted the project, one step
further along. Measured, it has a signature of its own — early 0.215 against Ambience's
0.598 one step up, late 0.955, and 402 ms to mix where Ambience takes 138 ms. The wash
arrives *after* the first echoes have been heard as events. That is a bloom, so it is
called Bloom, and the name describes a measurement rather than a mood.

### Sample rates, and why a coefficient is not a setting

The host owns the sample rate and every coefficient is derived from it, so 44.1 through
192 kHz should behave the same. Verified rather than assumed:

```
  44100 Hz  total 1342.8 ms  250Hz 2.025 s   1kHz 1.963 s   broadband 1.743 s
  48000 Hz  total 1342.4 ms  250Hz 2.114 s   1kHz 1.947 s   broadband 1.730 s
  88200 Hz  total 1342.7 ms  250Hz 2.043 s   1kHz 1.935 s   broadband 1.638 s
  96000 Hz  total 1342.9 ms  250Hz 2.053 s   1kHz 1.919 s   broadband 1.668 s
 176400 Hz  total 1342.4 ms  250Hz 2.101 s   1kHz 1.969 s   broadband 1.551 s
 192000 Hz  total 1342.5 ms  250Hz 2.037 s   1kHz 1.953 s   broadband 1.524 s
```

Total network delay holds at 1342.4–1342.9 ms, a spread of 0.04 %, and the calibrated bands
land on a 2.0 s request at every rate. Delay lengths are chosen in milliseconds and then
snapped to primes, so the sample counts differ by rate while the times do not; a test
asserts each line's length in milliseconds agrees within 1 % across all six rates.

Broadband T60 does drift, 1.74 s at 44.1 kHz to 1.52 s at 192 kHz, and that is not a
calibration error: the figure integrates the whole spectrum, and at 192 kHz there is
content up to 96 kHz which the 6 kHz damping filter attenuates hard. More bandwidth means
more fast-decaying high-frequency energy inside the same statistic — the same reason
ADR-0023 says to quote the bands.

**Two silent bugs this audit found.** Reverb modulation depth was specified in *samples*:
`set_modulation` took `depth_samples` and the spine's maximum was 1.8, so the reverb
modulated half as deep at 96 kHz as at 48 kHz and a quarter as deep at 192 kHz. The
audible consequence is a tail that is less smooth on a session opened at a higher rate,
with nothing in the UI to explain it; the delay side had always used milliseconds
correctly. And the DC blocker had a hardcoded `r = 0.9995`, which is not a frequency — it
put the corner at 3.82 Hz at 48 kHz but 0.95 Hz at 192 kHz. Musically minor, since both are
below hearing, but the same class of mistake.

The general lesson, worth stating because it caught two things here: **a coefficient is not
a setting.** Anything stored as a filter coefficient, a sample count or a delay in samples
is implicitly tied to one sample rate. Store the frequency or the time and derive the
coefficient in `prepare`.

### Modulation depth, and the distinctness line that was a coin flip

R54 had been sitting ready for a judgement nothing could measure. `MAX_MOD_DEPTH_MS` was
0.5 ms, and the averaged `ringing` figures said 0.7 ms was better on both counts: lower
peakiness and, more interestingly, far less scatter across mode layouts, so how smooth a
tail sounds stops depending on which size you happen to be at. The cost is 5.3 cents of
peak pitch deviation against 3.8, both far below the ~11 cents where vibrato begins. What
the numbers could not say is whether 5.3 cents is audible as character. Play-testing said
it was fine, so the ceiling went to 0.7.

Everything that could be re-measured agreed. The shipped reading at density 0.97 went from
32.0 +/- 3.9 % peakiness to **25.8 +/- 2.5**, now below the 29.6 % an ideally diffuse tail
of the same decay reads, with the worst local peak falling from 238 % to 198 % — also
below the reference's 199. `throb` independently put 0.7 ms at **16.1 %**, the lowest point
of its whole depth sweep, lower even than 1.0 ms at 16.3: the new value is the best of
those probed rather than the top of a range that kept improving. The density sweep was
unmoved, as expected, since depth is not what decides echo density.

**Then `--regions` flagged Room and Hall as too close, where before it had said all nine
were distinct.** The obvious reading is that deeper modulation had blurred two
neighbouring landmarks together, and this project has a rule against believing the obvious
reading of one capture (ADR-0012). Four sample rates, which is four independent mode
layouts, each tree:

| layout | 0.5 ms, as shipped | 0.7 ms |
| --- | --- | --- |
| 44.1 kHz | all nine distinct | all nine distinct |
| 48 kHz | all nine distinct | Room and Hall collide |
| 88.2 kHz | Room and Chamber collide | Chamber and Hall collide |
| 96 kHz | all nine distinct | all nine distinct |

The old depth collides too, at a rate nobody had run it at, and which pair collides depends
on the layout rather than on the depth. One collision in four draws against two is not
evidence that depth caused it — this is ADR-0027's lesson a second time, in a metric that
had not yet learned it.

So the retraction is not about modulation at all. **"All nine regions are measurably
distinct" was never a property of the design; it was one draw of a lottery**, and the
README had been quoting its luckiest number. It said Plate mixes in 52 ms against Hall's
102, a factor of two. Across the four layouts those two read 67/107, 132/132, 92/87 and
82/112 ms — the gap closes to nothing and the *order reverses*. The separation that
genuinely earns the names is the far one: Plex at 452-572 ms against Chamber's 78-142.
The README now says that instead, and says plainly that neighbours can collide on a single
capture.

`--regions` is now the only metric here still reporting from one capture, which is R64.
The lesson is the same one ADR-0012 and ADR-0027 record, and the thing worth noticing is
how it arrived: not as a measurement that disagreed with the design, but as a measurement
that appeared to indict an unrelated change and turned out to indict itself.

### Two collision guards, one of them for a rate nobody uses

R24 held two things. The interesting half turned out to be the boring one.

The delay lengths are generated from formulas and then rounded to primes, which is not the
same as generating distinct lengths: two targets a few samples apart round to the same
prime, and two allpasses of exactly equal length in series are one filter with its effect
squared rather than two decorrelated stages. The line delays had a guard for this written
inline. The input chain called `nearest_prime` four times independently with no guard, and
the per-line diffusers had a partial one — each new diffuser was compared against the
first, so a clash between the second and the third went unchecked.

All three now go through one `prime_avoiding(target, taken)` in `util`, and a test sweeps
the standard rates plus forty arbitrary ones asserting every generated length is a distinct
prime. Distinct primes are coprime, which is the property the network needs, so the guard
only has to deliver distinctness; the test asserts primality beside it because either
without the other is worthless. Verified by mutation: restoring the independent
`nearest_prime` calls fails it.

**Then the obvious question — was any of this reachable?** Not at any rate a DAW uses.
Replaying the old logic across every length the network can generate:

| rate | unguarded per-line clashes |
| --- | --- |
| 8 kHz | 36 |
| 11.025 kHz | 5 |
| 16 kHz | 10 |
| 22.05 kHz and above | 0 |

and the input chain's four needed below 2.4 kHz to coincide, because its closest pair of
nominal lengths is 3.59 and 4.77 ms. So this fixed a latent fault, not a live one, and the
proof that no supported length moved is that `--density-sweep` and `--regions` come out
digit-identical either side of the change. Both facts are now in the comments, because code
that guards an unreachable case looks like code that can be deleted.

### What eight input diffusers buy, and where

The other half of R24: four allpasses is the bottom of the 4-to-8 range the literature
suggests, and nobody had measured 8. The count is a compile-time constant, so the
`diffusers` tool answers it by rebuilding, and it now reports early echo density meaned
over five mode layouts — early because the input chain sits outside the feedback loop and
therefore cannot touch the tail's density or its decay. All it can do is smear what arrives
before the network has mixed.

| density | 4 stages, 30.4 ms | 8 stages, 30.4 ms | 8 stages, 60.8 ms |
| --- | --- | --- | --- |
| 0.30 | 0.031 +/- 0.004 | 0.031 +/- 0.004 | 0.031 +/- 0.004 |
| 0.60 | 0.325 +/- 0.041 | **0.458 +/- 0.027** | **0.527 +/- 0.047** |
| 1.00 | 0.045 +/- 0.035 | 0.160 +/- 0.112 | 0.079 +/- 0.057 |

Three readings, three different answers, which is why the table has three columns. At
density 0.60 eight stages are plainly better and the second column is the one that proves
it: same total length, more stages, density up by several times the scatter. So it is the
staging that buys the improvement, not the extra smear, and the third column adds only a
little on top. At density 0.30 the figures are identical to three decimals, because the
spine has the chain bypassed there. At density 1.00 the scatter is larger than any
difference between the columns and the ordering is not monotonic, so nothing can be claimed
at the top end — the honest entry there is "unresolved", not the largest number.

Cost came out at +6 % ns/sample at 16 lines. That figure needed care: between-run drift on
this machine is larger, and the first comparison looked like +13 % purely because the two
builds were timed in different sessions. Measured as two interleaved pairs it reads
297.1 -> 315.1 and 316.3 -> 337.6, both about 6 %. A paired comparison beats a precise one
whenever the thing you cannot control is drifting.

Nothing changed in the shipped build. The measurement says the count belongs on the density
macro — high in the middle, bypassed at the clean end, where no benefit is demonstrable at
the top either — and that is a design question about whether a varying count is a count or
a second smear ramp, plus a round of re-checking the landmarks that live at mid density.
R66.

## The first picture of the editor, and the two things it showed

Until now nothing in this project could draw a glyph. Layout was checked by arithmetic —
`COLUMN_ROWS` against a count of the rows in the source — and by eye in a DAW. ADR-0021
is the record of what that costs: `default_fonts` is not a default feature of egui, so
every label in the editor rendered as a tofu box, a correct layout with no text in it,
and it was found by dogfooding because no test could see it.

The gap was never in the layout. It was in two things around it: `NiceEguiApp::ui` is
handed a `baseview::Frame`, which wraps a live window, and every control needs a
`ParamSetter`, which comes from a host-built `GuiContext`. The frame was never used by
the layout at all, so lifting the body into a free function removed the first; `GuiContext`
turned out to be constructible from any `GuiContextInner`, so a stub that counts gestures
rather than forwarding them removed the second. What runs headlessly is the shipping
layout, down to the widget — only the host is stubbed.

Two things worth recording about making it work. The frame has to run **twice**: egui is
a two-pass layout for anything that sizes itself from its contents, and the first pass
returns a window still settling. But the font atlas arrives as a texture delta on the
*first* pass only, so discarding that pass loses it — and epaint announces this by
panicking on a dropped unapplied delta, which is a better failure than a silently
textureless picture. The two deltas are merged instead.

And the obvious cheap signal for the tofu bug does not work. Vertex counts cannot see it:
with the fonts removed the frame has *more* vertices, not fewer, because a tofu box is a
rectangle and a glyph is a sparse quad. Measured on this tree, 10356 vertices without the
fonts against 9792 with them, both with a 2048x32 atlas present. Only glyph coverage
distinguishes the two, so that is what the test asks — and with `default_fonts` taken off
the dependency it names 84 characters with no glyph, which is the ADR-0021 failure caught
by a test for the first time.

Then the first render was looked at, and it had two faults in it that nobody had seen in
a host:

* **The region map is below the window.** The three columns sit in a horizontal layout,
  and `ui.separator()` in a horizontal layout takes the whole available height — so the
  columns row fills the window and the separator and map placed after it land past the
  bottom edge. `MAP_HEIGHT` has been budgeting 144 px for a widget nobody could see.
  Rendering at 1672x1400 puts the map at the bottom of that window too, which is how we
  know it is the layout and not the size. R67.
* **The artwork is louder than the labels.** The dark ground is a high-contrast sputter
  and the left column's labels lose against its bright patches. R68.

Neither is subtle once you can look at it, and neither was visible in six months of
arithmetic. That is the argument for the artefact, and it was repaid on the first frame.

## A panel behind each section, and the separator that had been eating the window

R68 said the labels lost against the ground. The answer is a translucent panel behind
every section — a known, even tone under the text, with the ground still reading through
it at `PANEL_ALPHA`, and a shadow to put the panel in front rather than painted on. One
`section` helper draws every one of them, and the fill is chosen from `dark_mode` rather
than hard-coded, so the same treatment serves both finishes.

Two things fell out of it that are worth more than the panels.

**The columns were never 280 points wide.** `COLUMN_WIDTH` was built by adding up a label,
a slider and some spacing. But `ParamSlider` sizes its value box to the text inside it, so
a row is as wide as its longest formatted value and no arithmetic in the editor can know
that. Measured, the widest section wanted 388.5 points against a model of 280 — the model
had understated every column by a third since it was written, and nothing noticed because
nothing drew the thing. `PANEL_WIDTH` is now that measurement, rounded up, and
`every_section_panel_is_the_same_width` catches both directions: a panel narrower than the
rest is a section that was not stretched, and a wider one is a row that outgrew the width.
The failure mode it was written against is real — when the panels first went in, the
dropdown-only sections came out 100 points short and the column edges were visibly ragged.

**R67 fixed itself, twice over.** The region map was below the bottom edge because
`ui.separator()` in a horizontal layout takes the whole available height, so the columns
row filled the window and anything after it was pushed out. With panels grouping the
sections, those vertical rules had nothing left to do and came out — which was most of the
fix. The rest is that the map is now an `egui::Panel::bottom`, so it claims its space
before the columns are offered what is left and cannot be pushed anywhere.

That last change makes the height model mean something different, and the test had to
change with it rather than be made to pass. The columns scroll and the furniture does not,
so across is a hard fit — nothing scrolls sideways — while down the question is whether
the chrome and the map leave a usable scroll area. The honest model, once it counted the
panels, read 1262x990 against a 941-tall window: the columns want about fifty points more
than they have, which is a scroll of roughly one row. That is the layout working, and
saying so in the test is better than shaving constants until an inapplicable assertion
goes green.

## Two gains that were always there, and a claim that could not be measured

R21 shipped as two parameters and about six lines of arithmetic, which is not interesting.
What is interesting is that the capability it added had been one character away the whole
time, and nobody could see it.

The reverb's pre-delay was written `fed + delay_out * send`. That `fed` is an implicit
gain of 1.0 — a parameter that exists, is always at unity, and appears nowhere because
multiplying by one leaves no trace in the source. Its consequence was large: the network
heard the dry signal *whatever the send was set to*, so turning the send up added the
repeats on top of the dry feed rather than replacing it, and the two halves could not be
put in a line at any setting. The plugin was described as doing series routing and did
not. D9 is where that was first noticed, by reading the sum rather than by listening, and
R21 had the premise backwards until then.

The lesson is about where to look. An implicit unity gain is invisible to every tool here:
it is not a parameter, so the count test cannot see it; it has no hover text, so the
explain test cannot; it is not a figure, so no measurement bin reports it. Reading the
sums in `process` and asking what each term's coefficient *is*, out loud, found two of
them in one pass.

The second thing worth recording is what to do when the claim cannot be measured.
`dsp-measure` depends on `dsp-core` only and cannot capture the assembled plugin
chain — the R53 gap — so there is no number to put against "the halves are now in series".
Three dishonest options were available: assert it in a comment, measure something adjacent
in `dsp-core` and imply it covers the chain, or call listening a measurement. What was
done instead is to extract the two sums as free functions and state the routing positions
as a table the test walks, which is the same move R58 made with `audible_halves`.

That is worth being precise about, because extraction can look like architecture when it
is not. `delay_input` and `reverb_input` are each called from exactly one place and buy no
reuse, no abstraction and no flexibility. They buy testability and nothing else. The
honest description is that the test could not be written without them, and the table in
`the_feeds_place_the_halves_in_series_or_parallel` is the documentation of what the
routing does — six named positions with the two sums written out — rather than a proof
that the chain sounds like anything in particular. Listening is still the other half, and
it is still not a measurement.

## A bug that only the pixels could show

R39 and R40 are the first change here whose result is a picture rather than a number, and
that turned out to matter more than the widget did.

The knob's filled arc is a polyline, and at a knob's minimum its points are all the same
place. `egui::Shape::line` takes a normal from each segment; zero-length segments give
NaN normals, and the shape rasterises as a filled square over the whole widget. Every
knob at zero drew as a black box.

What is worth recording is that no existing check could have caught it. The layout was
correct — `the_column_counts_match_the_layout` and `every_section_panel_is_the_same_width`
both passed. The arithmetic was correct, and `knob_step` would have passed any test
written for it. The parameter reached the host, had hover text, and sat in range. The
defect existed only in the rasterised output, and before R48 there was no rasterised
output to look at outside a DAW.

So the sequence was: render, look, see two black squares, and only then know there was a
question to ask. That is not how anything else in this project has been found. Every
other bug here was caught by a measurement that already existed or by a test written
because something was suspected. This one needed a picture first.

The test that now guards it walks every vertex in the tessellated frame and asserts it is
finite. It is a cheap and very broad check — it knows nothing about knobs — and that
breadth is the point: the next NaN will come from a different shape, and the kind of
defect that reaches the pixels and nothing else is exactly the kind nobody will think to
write a specific test for.

The other half of the pair is quieter. R40 moved five controls into a cluster above the
columns, and removed them from the sections they came from rather than leaving a copy
behind. A control in two places is a control whose value has to be checked twice, and the
cost of the duplicate is paid by the reader every time rather than by the author once.

## Converting the whole editor to knobs made it smaller

The expectation was that it would not fit. A slider row is 378 by 22; a knob cell is 78
by 108, five times the area. Converting forty-odd controls from one to the other should
have been a large increase in height, and the plan was to accept scrolling.

It came out the other way, and the reason is worth keeping. A full-width row spends its
width on one control: a 116-point label, a 150-point slider and 112 points of nothing.
Three knobs fit in that width. The editor had been three columns of 396 in a 1672-point
window with 450 points of it empty down the right-hand side, because a column had to be
wide enough for a row. Knobs made four columns possible, and four columns of shorter
sections is less tall than three of taller ones.

So the layout now fits a window it did not fit before, with more visual weight per
control rather than less. That is not a trade that was expected to be available.

### The measurement that kept being wrong

Every single layout change in this ticket broke `the_column_counts_match_the_layout`, and
every time the count the test derived from the source was right and the one written by
hand was wrong. Six rows in a column that had five. Five knob rows where four were
modelled. The habit this reinforces: when a model and a count disagree, the count is
usually right, and a model that cannot be checked against one is a guess with a number
on it.

The same thing happened a level up. Three band panels were given hand-computed widths —
five knobs, two gaps, a monitor label and two buttons — and the sum was 92 points short
of what egui laid out. Rather than find the missing 92, those panels now shrink-wrap and
the width test skips them: a sum that has to be maintained by hand against a layout is a
sum that will be wrong again on the next edit.

### Making the fit test honest changed the design

The old test asked only whether the columns had a usable scroll area. Rewriting it to ask
whether the tallest column actually fits is what produced the last three changes, in
order: the output chain moved to a band across the top, Channel Mode moved into the title
row's empty half, and the four delay toggles paired two to a row because a toggle is a
label, a switch and the word Off, and a full row to carry one bit.

None of those were design ideas that arrived on their own. Each was the cheapest way to
find the next forty points, and each one is better than what it replaced — the band
groups the controls that are set while listening to the whole plugin, and four toggles in
two rows read as two pairs, which is what they are.

### Showing the control that is live

`process` reads the delay time from either the Time parameters or the Div ones depending
on Tempo Sync, and the pair it does not read contributes nothing. The editor had always
drawn both. Turning a Div knob with sync off does nothing and says nothing about why,
which is a worse failure than the control being absent, because it looks like the plugin
is broken rather than like the control is elsewhere.

One cell now shows whichever is live, with the group caption carrying the mode — Time or
Division — and the knobs staying L and R in both. This is one answer to R57 and it does
not generalise: it works only because there is something else to put in the same place.
Where a control is inert with nothing to replace it, R57's choice between disabling and
hiding is still open.

## Putting a thing on screen is how you find out it should not be there

R67 was a fix: the region map had been laid out after the columns, the columns pushed it
past the bottom edge, and nobody had seen it for months. Moving it to a bottom panel so
it claims its space before the columns are offered what is left put it back where it
could be looked at.

The first proper look at it, in REAPER, said to delete it. Not because the three faults
filed against it were wrong — the axis labels really were clipped, the 11:1 aspect really
did stretch the ellipses into lines, and the notation line really did repeat the Region
row — but because fixing all three would have produced a better picture of a projection
that is not worth the space. The space is three axes and a map has two, so the map
already had to decide membership by the real three-axis distance and colour the outline
accordingly, to avoid lying about which region a point is in. A picture that has to be
annotated to stop it misleading is doing less work than the words it sits under.

What stayed is the part that was carrying the weight anyway: the Region line, which
names where you are, and Go to, which moves you. Those are in the reverb column and were
never the problem.

The measurable consequence is the interesting one. The map was 134 points plus its panel
chrome, pinned to the bottom, taken off every column. Removing it took the room available
to a column from 530 points to 690, and the four columns stand at 506, 506, 519 and 460.
Before this, the largest thing that could be added to the tallest column was 11 points —
which is to say nothing at all, and R74's tap controls had nowhere to go. This is the
first change in a while that gave space back instead of spending it, and it did so by
deleting a feature rather than by tightening a layout.

The general form, which has now happened twice here: R67 and this are the same ticket
seen a year apart, and the useful step in both was getting the thing in front of someone
rather than reasoning about it. The map could not be evaluated while it was off-screen,
and once it was on screen the evaluation took one session.

## A capture that could not see the thing it was capturing

R74 built taps and `--bin taps` measured them, and the PCM70's Circular Delays layout came
out exactly where it was asked for: 292.0 ms right at -3.00 dB, 584.0 left at -0.00,
875.9 centre at -0.00. On the strength of that, R72 was written up as substantially
answered and the commit message said so.

It was captured at zero feedback. That was a deliberate choice and a defensible one — with
the loop running, the repeats land on top of the taps and no single peak is attributable
to one or the other, so zero feedback is how you measure where taps are. The mistake was
not the capture. It was concluding something about the preset from a measurement that had
the preset's defining feature switched off.

Running the same layout at feedback 0.5 and printing the balance of each arrival:

    292.0 ms  +1.00   584.0 ms  -0.48   875.9 ms  -0.15
    1167.9 ms -0.15   1459.9 ms -0.15   1751.9 ms -0.15

The image stops moving after the third arrival and never moves again. "Circular" is the
name of the preset and the thing it is famous for, and this engine does it twice and then
stops.

The cause is a direct consequence of ADR-0039 and is not a bug in it. A tap is defined as
heard and never recirculated, so the delay feeds back its base tap alone; what goes round
the loop is a fixed mixture that decays. The PCM70 sums its first two taps *into the
feedback bus*, so the recirculating signal is re-panned on every pass. Both machines put
their arrivals on the same grid — multiples of the base time — which is exactly why the
zero-feedback capture looked like a match: the times were right, and the times were never
the hard part.

Two things to take from it. The first is that a measurement with a feature disabled cannot
support a claim about a preset whose identity depends on that feature, however exact its
numbers are; the numbers being exact is what made this convincing. The second is more
useful: a second recirculating tap is not more of what R74 built, it is a two-tap feedback
bus on one line, which is R75's multi-delay stability question in its smallest possible
case. The cheapest route to R75's answer may therefore be this preset rather than the
network.

## The distinctness line was three different answers depending on the draw

R64 said `--regions` reported distinctness from a single capture and should average the
way `ringing` already does. It now measures every figure over five mode layouts — small
nudges to Size, which re-roll which modes land in the band without leaving the region —
and flags a pair only when it collides in most of them.

The size of the problem is worth recording, because it was larger than the ticket
guessed. Run against single layouts, the same shipped settings give:

    layout -0.06   Chamber and Plate too close
    layout  0.00   Room and Hall too close
    layout  0.03   Room and Hall too close
    layout  0.06   Room and Chamber, Room and Hall, Chamber and Plate

One capture, one verdict, and the verdict ranges from one pair to three — and not the
same pair. A tool that answers a yes-or-no question differently depending on an
unobservable is not reporting a weak result, it is reporting a different thing each time.

Averaged, one collision survives: Room and Hall, in four layouts of five. Chamber with
Plate and Room with Chamber are now printed too, as sub-majority near misses rather than
silently dropped, because "collides in two of five" is information and hiding it would
repeat the original mistake in the other direction.

The surviving collision is the useful part, and it points at the metric rather than at
the regions. Room and Hall are an octave apart in size and 0.17 apart in density, which
is not subtle, and they still measure the same. Echo density has no resolution left up
there — mid reads 0.973 against 0.990, late 1.004 against 1.002, both pinned at unity —
so only the early window still discriminates. And size and density push mixing time in
opposite directions: Hall is bigger, which should mix slower, and denser, which mixes
faster, so 182 ms against 140 ms is two large effects nearly cancelling. R79 carries
that, and says to fix the measure before moving any landmark.

The general lesson is the one ADR-0012 and ADR-0027 already taught in other metrics, with
a sharper edge: averaging did not merely tighten the error bars here, it changed which
question got answered. Before, the tool said "all nine are distinct" or named a pair,
depending. Now it names a pair and shows its confidence, and the pair it names is one a
single capture at the default layout also named — which is luck, since the layout one
nudge away names a different pair and no amount of care in that capture would have
revealed it.

## The middle of the density axis was fine all along

R65 held that the modulation ramp starting at density 0.55 starved the middle of the
axis, and that the room point's measured peakiness was the evidence. The ticket was
honest about why it was not ready: `ringing` only ever measured density 0.97, so the
claim was about a region nothing had looked at. The sweep now exists, meaned over five
mode layouts at fixed size and decay, and the hypothesis does not survive it.

Below the ramp, where modulation is exactly zero, the tail reads 29.0, 28.3 and 27.5 %
spread at densities 0.30, 0.40 and 0.50, against an ideally diffuse reference of 29.6 %.
Those are not failures to be fixed by starting the ramp earlier; they are at or under the
calibration. Readings under the reference are also not an error: the reference is Gaussian
noise with a matching decay, a random field fluctuates on its own, and a deterministic
network is entitled to be smoother than one.

The sweep did show something, and the something turned out to be mostly scatter. There is
a noisy shoulder just above the ramp's start — 37.4 +/- 10.6 % at density 0.600 sitting
between 25.5 +/- 0.9 at 0.575 and 26.0 +/- 1.8 at 0.625 — and the obvious structural
suspect, the line count stepping from 8 to 16, is ruled out by the step landing between
0.525 and 0.550 where the reading is one of the best on the axis. Two points whose error
bars overlap are not two points, which is ADR-0012 and ADR-0027's lesson turning up in a
third metric that had not learned it.

The effect that does survive is narrower than the ticket's and worth stating carefully.
Forcing modulation depth at the noisiest density and leaving everything else to the spine,
the mean moves little and unreliably while the scatter falls from over 10 % to 2-3 %. So
modulation in the shoulder buys *predictability across mode layouts*, not a smoother tail
on average. That is a real property and a modest one, and it is not what the ticket
claimed.

The methodological point is the one that keeps recurring here in different clothes: this
project's metrics scatter by more than the effects being chased, so a hypothesis built on
a single figure is a hypothesis about that figure. The right response to "the room point
measures 39.1 %" was never to adjust the ramp; it was to measure the axis. Having done
that, the number could not be reproduced at these settings and should not be quoted
against them, because the sweep fixes size, decay and damping to isolate density and the
original did not.

## The capture was shorter than the thing it was measuring

R34 asked whether the first-order bass shelf's gradient is limiting in practice — the
ticket's evidence was that a 400 Hz shelf delivers 1.82x of a requested 2.0x at 125 Hz.
Answering it meant measuring the achieved multiplier across the range, and the first pass
very nearly got a wrong answer for a reason that had nothing to do with filters.

`measure`'s default capture was `t60 * 2`, at least 2 s. Bass multiply is the one setting
in the whole design that makes a band *outlast* its request, so at multiplier 4 a 2 s
request produces a 125 Hz band of over 6 s and the tool was fitting it inside 4 s. A
Schroeder fit over a truncated tail reads low, and quietly: the r^2 was 0.9979, which is
the comforting kind of wrong. At multiplier 4 the band read 6.02 s on the default capture
against 6.43 s on a long one, and 6.89 s against 7.76 s with the crossover raised — an
eleventh of the effect, missing, in the direction that made the control look worse at
exactly the settings the ticket was complaining about. The default now scales with the
multiplier.

The answer, once measured honestly, was no on four grounds, and ADR-0040 carries them. The
one worth repeating here is that the ticket's diagnosis had the geometry backwards. "The
control never quite does what it says well below the crossover" names the wrong region:
well below the crossover is where a shelf delivers all of its gain. At a 400 Hz crossover,
125 Hz is 1.7 octaves down, which is inside a first-order transition rather than past it,
because that transition spans several octaves. The shortfall was the near field of the
knee, and raising the crossover recovers 1.96 of a requested 2.0.

There is also a counter-lesson here worth recording, because this log has been building a
habit in one direction. Band T60 is *not* a lottery: nudged over five mode layouts it read
3.637, 3.635, 3.633, 3.630 and 3.632 s, a half-spread of about a tenth of a per cent.
ADR-0012 and ADR-0027 earned their caution on mixing time, peakiness and echo density,
and it would be just as careless to average everything by reflex as it was to average
nothing.
The question is always whether the scatter rivals the effect, and here it does not come
close.

## The zipper was not a missing smoother

R19 said the density macro zippers and guessed at a missing smoother, with the sensible
caveat that the target should be identified rather than everything smoothed by reflex.
Identifying them took a new bin, `zipper`, and the guess turned out to be wrong for every
target that actually steps.

The method is worth keeping. Feed a steady sine; an LTI network fed a sine puts out a sine
at the same frequency, so a settled output satisfies the exact second-order recurrence for
a sampled sinusoid to numerical noise. Sweep density across blocks, check each block
boundary against that recurrence, and a step shows as a spike against almost nothing. Two
earlier versions of the metric were worse in instructive ways. Linear extrapolation instead
of the recurrence carries the sine's own curvature, a 2.8 % floor at 1 kHz that buried the
quieter targets. And normalising by the run's own median error — rather than by output RMS
— flattered whichever target left the tone cleanest between its steps, scoring `lines` at
222x partly for being clean in between. Normalise against the signal, not against the
measurement.

Three of the six targets never leave the floor: scatter, pan spread and modulation. Pan
spread does not even survive into the plugin, since Width calls `set_pan_spread` again
immediately after the spine. Three step — line diffusion at 27 %, input diffusion at 14-20 %
and lines at 194 % of RMS — and the step heights are rate-independent. Sweeping sixteen
times slower left the worst boundary within a few per cent of where it was, and for `lines`
slightly worse. That is what refutes the smoother: a smoother changes how often a quantised
target crosses a boundary and never how tall the boundary is.

The two diffusion targets snap because `update_timing` and `update_input_diffusers` both
end in `set_delay(scaled as usize)`, so each allpass delay truncates to a whole sample and
re-lands as the control sweeps. That is the part worth remembering, because it is the price
of an earlier fix rather than an oversight: the delays are scaled by the amount so that
turning diffusion down shortens the loop instead of leaving about 110 ms of bypassed delay
behind, and that scaling is exactly what drags them over integer boundaries. The fix for
one mechanism built the next one.

`lines` is not a smoothing problem at all. Changing the count redistributes every prime
delay and starts the new lines from zero state, which is a structural discontinuity; its
step count also overstates it, since after a count change the network needs most of a T60
to re-settle and is not a sine while it does, so those boundaries are one event and its
wake rather than hundreds of clicks. It is R80 now, and the cheapest idea there is not a
crossfade but a delay layout whose first `n` entries do not move when the count doubles.

## Half a fix measures like no fix at all

R19's quantised targets got their fractional delays, and the first measurement said the
per-line chain had not improved by a single per cent. The input chain had gone from 14.21 %
of output RMS to 2.23 %; line diffusion sat at 25.88 % against 26.95 % before. Same change,
same mechanism, one chain fixed and one untouched.

The difference is that the per-line diffusers are inside the feedback loop and the input
diffusers are not. `recompute_gains` computed the per-pass decay gain from
`line.loop_length as usize`, and the loop length is fractional precisely once the diffuser
delays inside it are. So the delays stopped snapping and the *gain* went on snapping, once
per whole sample of loop length. The test that now guards it puts a number on how much of
the control that was: the gain held still across 1337 of 2000 steps of a diffusion sweep,
then jumped. Two thirds of the sweep was quantised, and the fix for the visible half left
all of it in place.

Worth keeping as a shape rather than as a fact about this code. A quantisation that feeds a
calibration is two quantisations, and fixing the one you can see leaves a measurement that
looks exactly like failure. The reason it took a second look rather than a rethink was that
the input chain *had* moved: one of two identical changes working is a much better clue
than neither working.

Choosing the interpolator was the other decision, and it went against the cheap option on
measurement. Linear costs 399.85 ns/sample against cubic's 584.01 and the original's 302.64,
which is tempting until the tail is measured: linear took the 8 kHz band from 0.959 s to
0.808 s. An interpolator inside a feedback loop pays its high-frequency loss once per pass,
so linear's Nyquist null is not buried here the way it would be in a send effect. Cubic cost
1.93x and moved 8 kHz by two per cent. Doubling 1.5 % of a core to 2.8 % is what it cost to
make the project's main macro usable while moving.

The fix then moved something nobody aimed it at. Early echo density rose slightly at every
landmark — Ambience from 0.608 to 0.685, Plate from 0.960 to 0.978 — because the loop length
the gain is calibrated against is now the loop the signal travels, and unrounded diffusers
smear a little more. That was enough to change which pair `--regions` flags, from Room with
Hall to Ambience with Hall. Two entries ago this log recorded that averaging had found a
real collision; the honest update is that the collision is real and its *name* is not
stable, which is a stronger argument for the measure being blind than either reading alone.
A verdict that a bug fix elsewhere can rename was never a verdict about the landmarks.

## Channel mode cannot break the ring handoff, because there is only one entry point

R20 asked whether a stereo input starts two lines at once rather than letting a ring hand
off from a single entry. It had already been ruled out as the cause of the pan skew, since
a left-only input measured identically to both channels, and the ticket was honest that
this settled the balance and not the circulation.

The structural answer closes the rest, and it is one line of the injection:

    let placed = x - side * self.lines[i].pan;
    ... placed * self.input_gain[i]

There is a single per-line input vector, shared by both channels. Stereo content enters as
an amplitude trim at each line, not as a second entry. At full input focus `input_gain` is
1.0 for line 0 and exactly 0.0 everywhere else, so a stereo input cannot start a second line:
the second line's gain is zero. The handoff is enforced by the input vector, which knows
nothing about channels.

Worth recording because the question was reasonable and the answer is not in the place the
question pointed at. "Does the stereo input start two lines" sounds like a question about
mid/side, and it is really a question about whether the input vector is per-channel. It is
not, and once that is seen there is nothing left to measure. The measurement that had
already been taken — left-only against both, identical to three decimals in every window and
at every ring count — was not weak evidence pending a better experiment; it was the
prediction of the code, confirmed.

What the same renders did turn up belongs to R22 rather than R20: the skew rises with the
group count, +0.082, +0.222 and +0.302 over the first 250 ms at one, two and four rings, and
the fourth row is the identity rather than a ring at all.

## The documented feature produced silence, and it was filed as a skew

R22 had been open a long time as a pan skew: four rings over eight lines leaned +0.22 right
under input focus, no pan pattern fixed it, and the two proposed ways out were to spread
focus across the ring entry points or to drop the ring count. Asked to drop the count, the
first step was to measure what deleting it would cost, and that is what turned the ticket
over.

Two things came out. The first is that the skew was never in the pans. At full focus the
per-line input gains on eight lines read `[2.83, 0, 0, 0, 0, 0, 0, 0]`, and rings never cross,
so every ring but line 0's was silent. The lean grew with the ring count because a shorter fed
ring reaches less of the field. No pan pattern could fix a problem in the input vector, which
is exactly what the ticket had observed without drawing the conclusion.

The second is worse, and it is the entry worth keeping. Two rings collapsed onto opposite
sides with the input placed by pan is the documented way to get two separate reverbs out of
parts that already exist. Used exactly as documented, it produced silence. At full focus the
only fed line is line 0, which separation puts at pan +1, and for a left-only input
`placed = mid - side * pan` is `0.5L - 0.5L = 0`. The single line receiving input received no
signal. Measured: 0.000000 of energy on both sides. A feature with a doc comment, a test for
its geometry, and a dogfooding request behind it, which could not be used at all.

The geometry test is why it survived. `full_separation_collapses_each_ring_onto_one_pan`
asserts the pans land where dual mono needs them, and they do — the pans were never wrong.
Nothing asserted that audio came out. A test on the arrangement is not a test on the result,
and this one has passed over a feature that emitted nothing for as long as it has existed.

The fix is one comparison, `i < groups` for `i == 0`, plus recomputing the vector when the
topology changes, since the group count now feeds into it. Dropping that second part is a
mutation the first version of the new test did not catch, because it set focus after the
topology and so recomputed the vector anyway; the test now sets focus once, before, which is
the only ordering that can see a stale vector.

The general lesson is about where a deletion decision gets checked. "Drop the control" was a
reasonable call on the evidence the ticket carried, and the evidence was wrong in a direction
nobody had reason to suspect. Measuring the cost of a removal before making it found a bug
that had been mis-filed as a limitation for as long as the ticket existed.

## The matrix was blamed for something the allpasses were doing

R51 had a clean observation and the wrong suspect, and the suspect was in the title: "decay
runs long when the network is not mixed". R32 had measured a 2 s request reading 2.41 s at
the identity and 2.07 s at full scatter, in every octave band, with r-squared of 0.993 to
0.999. That was careful work — it had already ruled out ADR-0023's broadband bend by
checking the bands, and a sparse tail defeating the fit by checking the straightness — and
it still pointed at the wrong part of the design, because scatter was the axis being swept
and so scatter was what appeared to matter.

The first measurement that mattered took one line and no matrix at all. At the shipped
maximum coefficient of 0.65, a single isolated line reads 2.62 s at 500 Hz for a 2 s
request, +31 %. There is nothing for the matrix to be doing. The ticket's own reasoning had
said "an isolated line should decay at the requested time" and treated that as established;
it was the one claim nobody had put a number on.

Sweeping the grid then inverts the story. At coefficient zero, scatter from 0 to 1 moves
nothing anywhere — every band within a few per cent, no trend. At 0.3, nothing. The scatter
dependence only appears once the coefficient is deep, and it appears because **mixing makes
the measurement better, not worse**: coupling the lines lets energy leave a line where a
mode is slow for one where it is fast, which narrows a spread of decay rates the allpasses
have opened. Read from outside, a control that narrows the error looks like the control that
causes it.

That spread is the whole mechanism, and the loop's poles say so exactly. The
characteristic polynomial of a line — delay, allpass chain, gain — is monic with constant
term `-gf`, so the product of its root magnitudes is `gf` whatever the coefficient is and
however many allpasses there are. The geometric mean pole radius is therefore exactly
`gf^(1/loop)`, which is exactly what `feedback_gain` solves for. Root-found, the mean does
not move at the seventh decimal between coefficient 0 and 0.8, while the slowest mode goes
from 2.000 s to 8.179 s and the fastest from 2.000 s to 1.323 s. The calibration is right.
It is right about the mean, and a Schroeder fit was never measuring the mean.

The fit-window sweep is the cheapest way to see that, and in hindsight it should have been
the first reading taken rather than the fourth. Fitting the same 500 Hz band over
successive 10 dB windows, coefficient 0 gives 2.042, 2.038, 2.043, 2.047 and 2.044 s — one
rate, read five times. Coefficient 0.65 gives 2.14, 2.38, 2.67, 2.91 and 3.07 s, climbing
toward the slowest pole's own 4.87 s and never arriving. A single r-squared of 0.998 over
one window says the curve is locally straight; it says nothing at all about whether the
thing has one decay rate, and that is the kind of reassurance this log keeps having to
learn not to take. ADR-0012's rule was "one method is a hypothesis". This is the same rule
wearing different clothes: one *window* is a hypothesis too.

Then the user-visible half, which was the reason the ticket was ready in the first place,
turned out not to exist. Measured along the shipped spine rather than along a hand-swept
scatter, every band lands within +6.4 % and -3.5 % of the request at every density, with no
trend. The 20 % needed deep diffusion with an unmixed matrix, and the spine cannot make that
pair: scatter finishes its ramp at density 0.70, diffusion does not reach its maximum until
1.0, so by the time the coefficient is deep the matrix is fully open. ADR-0005 staged those
two ramps in that order for reasons about how density should *sound*, and
`scatter_leads_diffusion_all_the_way_along` has asserted the ordering ever since. It has
been quietly holding a second thing up the whole time. That is worth writing down mainly as
a warning: a guard whose justification is in one ADR is now load-bearing for a decision in
another, and anyone relaxing it on the first set of reasons would reopen a fault in a
control they were not thinking about.

Two claims in the repository were wrong and have been corrected. `DensitySpine::apply_to`
said nothing it touches can "change its decay time"; the README said sweeping the matrix
"cannot change the decay". Both are true of the mean rate and false of the measured time,
and the gap between those two is the whole of R51. The `fdn` module header had the same
word doing the same quiet work — "a stable allpass of order M has *mean* group delay M" —
which was correct and was carrying more weight than its sentence admitted.

No compensation was added, and a test now makes adding one noisy. Pulling the gain down
until the fit reads 2.0 s would centre the late decay on the request by making the early
decay too fast; the modes span 1.41 to 4.87 s about a 2.0 s mean, and a scalar cannot
correct a spread. Calibrating against a T30 fit instead would make "Decay" mean "what a -5
to -35 dB least-squares reports", and the window sweep shows there is no window-independent
number there to calibrate against. ADR-0042 carries all of it.

The retraction worth keeping is about measurement geometry rather than DSP. R32 swept one
control and attributed the effect to it, at a setting of a second control that the shipped
macro never produces together with the first. Both halves of that are ordinary mistakes:
holding a parameter at a value the product cannot reach, and reading a correlation along
the only axis you moved. The isolated-line reading cost one run and would have redirected
the whole ticket.

## Twenty per cent more mixing that nobody can hear

R33 asked for two variations on the scatter generator: random cross-feed, and a variable
number of cross-feeds instead of one dense coupling. Both are now measured and both are
null, and the way they are null is worth more than either variation would have been.

The generator is `exp(s*theta(n)*K/sqrt(n-1))` for one fixed skew `K` of unit entries with
pseudo-random signs, so three things are free: the angle, the seed the signs come from, and
which pairs `K` couples at all. The angle turns out to have nothing left in it. Searched on
a 0.002 grid to 2.4 radians, the fan-out optimum lands on `BEST_ANGLE` to within 0.0 % at
every line count, which is the first independent confirmation of ADR-0026's table since it
was measured.

**The seed is a genuine degree of freedom by the matrix metric.** Ranked over 1500 seeds on
the worst fan-out share across 4, 8 and 16 lines, `GENERATOR_SEED` comes 1174th. Several
seeds read 9.2 to 9.25 at 16 lines against the shipped 7.67 — 48 % of the `n` ceiling going
to 58 % — and they do it at the existing table angles, with no reversal along the sweep, so
`mixing_rises_to_a_maximum_at_full_scatter` would still pass on a straight seed swap.

Then the impulse responses, diffusion off so the matrix is the only thing mixing, echo
density averaged over seven mode layouts as ADR-0012 requires:

```text
 NED 300-800 ms, 16 lines, scatter 1.0     mean    layout spread
 0x5EED1234, fan-out 7.67 (shipping)       0.947       0.207
 0xD35D3DE0, fan-out 9.25                  0.958       0.150
```

Eleven thousandths, against a spread of two hundred. At four lines the better-mixing seeds
measure slightly *worse*, 0.373 against 0.400. Twenty per cent more mixing by the objective
the angle table was tuned against buys about one per cent of the quantity ADR-0028 says
separates a delay from a reverb, and that one per cent is well inside the noise of which
delay lengths you happened to pick.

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
mixing time stops being measurable at all. The mechanism is visible in the matrix: a
circulant spreads every row widely and gives every line the *same* spreading pattern, one
shift along, so the arrivals keep landing on top of each other and the tail stays periodic
however wide each row is.

So the lesson is about the objective rather than about either variant. **Fan-out is a
within-family measure.** ADR-0026 used it correctly — one generator, one angle varying, a
property of the matrix that the control actually moves — and it stops tracking anything
audible the moment the family changes. Three figures in this entry are higher than the
shipped ones on fan-out and lower on echo density, which is as clean a demonstration as the
project is likely to get that a cheap matrix statistic is not a stand-in for the capture.
Anything compared across *structures* rather than across settings has to be compared on echo
density, and R27's figure-eight is exactly such a comparison.

Two smaller results, recorded so nobody re-runs them. Gaussian magnitudes instead of unit
signs are worse, mean peak fan-out 6.76 against 8.03 at 16 lines over 400 seeds, which
confirms the reason already written beside the draw in `Mixer::new`. And sparsity buys no
CPU whatever it does to the sound: `exp(sK)` is dense however sparse `K` is, so a cross-feed
count is a character control and never a performance one — it would need its own measured
angle table per count, for a character difference the capture says is a loss.

The four-line corner the ticket pointed at is not a matrix problem either. Echo density
there peaks near 0.48 at scatter 0.70 and falls above it under every generator tried,
including the one that reaches a Hadamard. Four delay lines cannot make a diffuse tail, so
the reversal is a property of the line count rather than of the mixing, which is what
`mixer`'s own header already said and is now checked against three more generators.

## Teeth are not periods, and that is why two lines cannot be a plate

R27 wants a Dattorro figure-eight, and the ticket's own framing was that it belongs beside
`Fdn` as a sibling — the same blocks, a different structure. Measuring the baseline first
said otherwise, and then measuring the fix said something better than either.

The baseline is `plate`: two delay lines cross-coupled by the ring, heavy in-loop
diffusion, which is the figure-eight's shape expressed in this structure. It reads 0.024
over 30-100 ms against 0.493 at four lines and 0.532 at sixteen, while reaching 0.931 over
300-800 ms against sixteen lines' 0.993. As dense as sixteen lines late and empty early.

The reason looked structural and turned out to be arithmetic. Dattorro's tank differs from
this network in exactly one way: he reads the loop from inside it, seven times a channel,
where this reads each line once at its end. Everything else is already here — the two
cross-coupled tanks are the ring at two lines, the in-loop allpasses are
`DIFFUSERS_PER_LINE`, the input chain is `INPUT_DIFFUSERS` — and the arrangement *within* a
line cannot matter, because the loop is linear and time-invariant, so a cascade commutes
and only the pickup points can tell two orderings apart. ADR-0039 had already settled what
a tap may do: an extra read position, summed to the output, never returned to the loop, so
the loop length and the decay calibration are untouched.

So `set_interior_taps` was built, and it half worked. At two lines the early window goes
0.024 to 0.226, a ninefold rise, and every layout gets a measurable mixing time instead of
six of seven. But four lines without any taps still read 0.493. **Three experiments then
failed to close the rest of the gap, and together they explain it.**

*More taps.* Three give 0.164, six 0.226, ten 0.245. Each one adds less than the one
before, and the curve is heading somewhere around a quarter, not towards a half.

*Pickups between the diffusers.* Dattorro reads between his allpasses, so the obvious next
move was to sum the running value after each in-loop diffuser — free, no extra reads, and
differently smeared at each pickup. It did nothing: 0.025 against 0.024. Obvious in
hindsight, and worth writing down for that reason. The diffusers sit *after* the delay, so
every pickup in that chain has already paid the whole line delay; they are differently
smeared copies of the same late arrival, not earlier ones.

*Input diffusion.* The other candidate was the input chain, which is where a plate's early
smear is usually credited. Swept from zero to the full length of the chain it moves the
early window at four lines, 0.376 to 0.493, and **not at all** at two, 0.027 to 0.024. That
asymmetry is the clue that settles it: the input chain smears what arrives, and at two lines
almost nothing arrives in that window to smear.

**A recirculating line has one period however many places it is read.** Reading it at seven
positions gives seven teeth on one comb, repeating in the same pattern lap after lap. Four
independent lines give four incommensurate periods whose superposition is aperiodic, which
is what echo density is measuring. Teeth are not periods, extra teeth saturate, and from
four lines up they actively cost: loud correlated copies make an already aperiodic early
field bursty, which is why four lines with taps reads 0.268 against 0.493 without them.

The consequence for R27 is the useful part. **A figure-eight has two loops, so it is subject
to exactly this limit**, and the ticket's claim that it is the topology behind most plate
algorithms worth copying is not a claim about early density. Whatever a Dattorro plate is
worth copying for — the stereo pattern its taps make, the particular colour of two long
tanks — it is not an early field that two periods cannot produce. Anyone proposing the
sibling network now has a number to beat and the reason it will be hard to beat.

What survives is worth having and is not what it was built for. The taps improve the mid
window, the late window and the mixing time at *every* line count: at sixteen lines the
mixing time drops a third, 244 ms to 163 ms, with the early window unchanged. A control
added to rescue two lines turns out to earn its place at sixteen.

Two cautions for whoever uses it. The cost is 2.0x the network at two lines and 3.4x at
eight — six cubic reads a line, scattered through a buffer far larger than the cache, so
the figure is misses rather than multiplies. And the normalisation treats the taps as
incoherent with the line ends, which they are not quite, so the whole response rises 0.7 to
2.4 dB rather than staying put. Both are measured by `plate` rather than asserted here.

## The spine does not drive the taps, because lines are the cheaper way to be dense

Wiring `set_interior_taps` into `DensitySpine` was the obvious next step and the
measurement talked me out of it. Three readings, all from `plate`, all averaged over seven
mode layouts, with the cost measured at the same spine positions.

*At the cloud end the taps buy nothing.* The spine at full density already reads 0.917 over
30-100 ms and mixes in 72 ms. Full taps there read 0.949 and 116 ms — the early window
inside the noise, the mixing time worse — for 646 ns a sample against 1402. More than twice
the engine for a wash.

*In the middle they buy a lot, at twice the price.* At density 0.40 the early window goes
0.236 to 0.405 and the mid window 0.657 to 0.848, which is a real change and the best this
control does anywhere. It costs 366 ns against 706.

*And that is exactly what the next notch of the existing axis costs.* At density 0.60 the
spine is at sixteen lines for 649 ns, reading 0.585 and 0.838 — denser early than eight
lines with full taps and within noise of it in the mid window, for the same money.

So the trade is not taps against nothing, it is **teeth against periods at equal cost, and
periods win**, which is the same conclusion the previous entry reached from the other
direction. Lines also come with everything else a line brings: another incommensurate
period, another pan position, another place for the matrix to send energy.

There is a second objection, and it would stand even if the cost comparison had gone the
other way. A leg that is on in the middle and off at the top is not monotonic, and ADR-0005
forbids that for a reason — but the alternative, ramping to full and holding, pays the
cloud end's doubled cost for the wash measured above. And a leg that makes density 0.40
measure like density 0.60 does not extend the journey, it compresses it: the spine would
need retuning end to end rather than gaining a seventh curve.

The taps stay an engine control, reachable by anyone assembling their own chain and not
driven by the macro. If they ever reach the panel they belong on the character tier, which
is where a texture that costs CPU and changes no measured density belongs.

What the middle of the spine actually wants is cheaper. Input diffusers sit outside the
loop and there are four of them in total, not six a line, so another four cost a handful of
operations a sample against the hundred-odd the taps add at sixteen lines. That is R66's
question, and this is the first measurement that says what it is worth answering for: the
density gap in the middle of the axis is real, and the expensive fix for it has now been
measured and declined.

## The network keeps the image moving, and the taps stop it

R72 ends on a question the delay cannot answer about itself: with the loop running, the
delay's repeats pin — stereo balance +1.00, -0.48, -0.15, -0.15, -0.15 and never moving
again, because this engine recirculates the base tap alone, so what goes round is a fixed
mixture that only decays. Does the network, which re-mixes everything it circulates, do
better at the plex end of the density axis?

**It does, and the first attempt to measure it said the opposite.** That attempt took the
stereo balance of 50 ms windows and found the image settling into a wobble of about ±0.2 at
every setting, with and without interior taps. A 50 ms window is coarser than one arrival at
these delay lengths, so it was averaging alternating arrivals against each other and
reporting the mean of a bounce as a settled image. The metric has to be per arrival. `plex`
finds arrivals as local maxima and weighs each as the signed area over a window around it,
per channel, combined as a magnitude — `taps`'s reasoning, where the peak understates a
fractional arrival, the energy mis-weights it, and only the area is both preserved by the
interpolation kernel and pan-invariant.

Per arrival, four lines, one ring, density 0.22, input focus 1.0, size 1.1:

```
  26ms +0.34   168ms -0.34   194ms +0.31   336ms -0.34   362ms +0.31   504ms -0.34 ...
```

It alternates and keeps alternating: 27 side changes in the first 12 arrivals across three
mode layouts, against the delay's pinned train. That is the structural difference the ticket
suspected and now has a number for. Every lap, the matrix re-mixes what is circulating and
the per-line pans place it again, so the thing that goes round is re-panned on every pass —
which is what the PCM70 gets by summing two taps into its feedback bus, reached here by
having a network rather than by routing a second tap.

**Interior taps destroy it.** Same setting, taps at full: 27 side changes become 3. Mean
absolute balance barely moves, 0.33 to 0.38, so the image is not narrower — it has stopped
alternating. The reason is the taps' one structural property: a tap inherits its own line's
pan, so it lays extra arrivals between the line-end arrivals *on the side the line already
holds*, and a run of same-side arrivals is what the detector then finds — six at +0.34 inside
the first 17 ms, then a run of negatives.

So interior taps are not free even where they add density, and the cost is in a quantity
nothing else here measures. This is the second thing R27's taps have been found to trade
away, after the CPU, and it is the one that would be audible at the plex end of the axis
rather than at the cathedral end: a bouncing multi-tap train is most of what the plex region
is for. If the taps ever reach the panel this is the measurement that says where they must
not be on by default.

## The preset was reachable all along, and the feature built for it makes a different sound

R72 asks for the PCM70's Circular Delays, and the property it is named for is that the
repeats keep moving around the image. Ours did not: with the loop running, balance read
+1.00, -0.48, -0.15, -0.15 and never moved again, because the base read alone recirculates
(ADR-0039), so what goes round is one arrival that only decays. The real machine sums two
taps into its feedback bus. So the obvious move, and the one this started as, is to let a
tap send into the bus.

That was built. `Tap::send` is a share rather than a gain — the base read is pinned at one,
the sends are weighed against it, the lot is divided by the total — so a round trip sums to
the Feedback value whatever the sends are and the stability criterion is the one the delay
always had. Normalising is what keeps this out of R75's territory: the bus cannot be
oversubscribed, so there is no new criterion to establish. Four tests, three of them checked
by mutation, and about 16 ns a sample for each sending tap.

**It does not make the sound.** With the second tap sending, the same layout reads balance
-0.02, -0.28, -0.09, -0.19 after the first two arrivals. Each later arrival is a sum of
paths that arrived through different taps, so it lands near the centre however hard those
taps are panned. A single line with fixed per-tap pans and a mono bus cannot bounce by
sending — it can only blend. The pinning went away and nothing took its place.

**And the preset was reachable before any of this.** Put the base read at the *end* of the
pattern and the earlier arrivals at negative spacings — shorter reads on the same line,
which is causal and has always been supported — and what recirculates is the whole pattern,
so the pattern repeats:

```
  292.0 ms  -3.00 dB   right      1167.9 ms  -9.02 dB   right
  583.9 ms   0.00 dB    left      1459.8 ms  -6.02 dB    left
  875.9 ms   0.00 dB  centre      1751.8 ms  -6.02 dB  centre
```

Hard panned throughout, 6 dB a lap, for as long as it decays. That is the preset, and it is
what circular means. The mistake was reading "the first two taps feed back" as a routing
problem when it is a loop-length one: the question was never which taps go into the bus, it
was whether the loop is the pattern or the pattern's first step.

The honest account of what was gained: the sends make a train that *multiplies*, arrivals
filling in at every multiple of the base time rather than at every pattern length, with a
blend circulating and a decay that is no longer one exponential — measured steps of -1.5,
-5.3, -3.0, -4.4 dB against an even -6.02. That is the multi-head tape arrangement, where
several playback heads feed the record head, and in this engine it is otherwise reachable
only by turning the network on, which the delay regime has by definition turned off. It is a
real sound and it is not the one the ticket asked for, so it is kept on that footing and not
on R72's.

The general lesson is the one this project keeps relearning from the other direction. Before
adding a mechanism, check whether the existing one reaches the target from a different
direction — here, a tap spacing is allowed to be negative, and nothing in the module said so
because nobody had needed it.

## The instrument can be measured now, and the first reading was about decay

`dsp-core` held components and no assembly, the plugin assembled them, and
`dsp-measure` depends on the core alone. So nothing could measure the instrument — only
its pieces, one at a time. That is R53, and the reason the test guarding preset notes has to
*forbid* measured figures rather than check them.

The chain is now `dsp_core::engine`, the one module in that crate allowed to know the
order of the stages. The plugin kept the parameters, the panel and the host contract and
became the adapter it should have been: resolve parameters onto the components, fill the
level ramps, hand over the block. Settings are still made on the components through
accessors rather than through a config struct, because a config over every parameter of
every component is a second copy of all of them kept in step by hand — and the engine does
not need one to be measurable. Levels are ramps the caller writes per sample, because a
host smooths its own way and a block-linear approximation of that is audibly not the same
on a moving fader.

**The first reading says something no component measurement could.** The same network,
asked for a 2 s decay, reads 1.72 s behind the delay alone, 2.12 s in series, and 2.52 s
with the delay muted and the send up. The routing changes the decay of the whole. That is
exactly the class of claim the retracted preset notes were making, and it was being made
blind — not because anyone guessed carelessly, but because the only measurable thing was the
network on its own, which reads 1.74 s and is the number anybody would have quoted.

Four properties became tests rather than prose. That the feeds place the halves in series or
parallel, which is R21's whole claim and was a paragraph in a module header. That Late Level
at zero matches a bare stereo delay to within a millionth, which is what "a complete delay in
front of the reverb" has to mean. That muting the delay does not stop it feeding the network,
because the send is pre-fader. And that a 37-sample block sounds like a 512-sample one, which
is what lets measurement capture at one block size while a host runs at another.

The port is also where a class of bug went away rather than being fixed again. Three
per-block buffers were once sized at construction and never resized while the guard measured
only one of them, so a long block got past the guard and indexed off the end. One owner for
all of those buffers makes the next omission impossible rather than caught, and the test that
used to compare two hand-maintained lists now checks that the guard asks the engine.

What this does not settle: a preset is still a pile of plugin parameters rather than a config
the measure crate can load, so the preset-note test still forbids figures. R53 stays open for
that half, and it is also the half the application split would need.

## A preset is a description of the instrument, and now it can be read back (R53)

The other half of R53. A preset was a snapshot of the plugin's parameters, which is a
snapshot of a control surface: normalised times needing a range to mean anything, divisions
needing a host, flags saying one value is a copy of another. `dsp-measure` sees only
`dsp-core`, so a named starting point was the one thing in the instrument that could not
be played by a measurement — the chain had moved (ADR-0044) and the presets had not.

The move turned on noticing that the control surface is not what a preset is about. Two
settings that resolve to the same figures are the same sound however they were reached; a
320 ms time typed into the Short range and a dotted eighth at 112 BPM differ in the editor
and nowhere else. So a preset became `Settings`: milliseconds, hertz, seconds, a count of
lines, the core's own enums, with `apply_to` putting it on an engine. ADR-0045.

**The plugin resolves rather than applies.** `process` builds a `Settings` from its
parameters every block and calls the same `apply_to` the measurement calls, which is the
point: one implementation of "settings to components", not two that agree until they
don't. Resolving in the plugin and applying in the core also puts each half where it has
what it needs — the tempo and the ranges are up there, and the components are down here.

Moving a table of eighteen presets by hand is how a figure quietly changes, so the port was
generated: the old table printed itself as resolved settings, the printout became the new
literals, and a temporary test compared the two tables preset by preset until the old one
could go. It passed on the first run, which is only worth saying because the alternative —
transcribing nineteen values apiece — would not have.

### The decay control is honest at 2 kHz and runs long in the bass

The first run of `--bin presets`, measuring what the names actually do:

| preset | asks | 250 Hz | 500 Hz | 2 kHz | 8 kHz | mixing time |
|---|---|---|---|---|---|---|
| Ambience | 0.30 | 0.38 | 0.31 | 0.31 | 0.26 | 192 ms |
| Room | 0.80 | 0.95 | 0.89 | 0.79 | 0.57 | 242 ms |
| Chamber | 1.50 | 1.84 | 1.71 | 1.52 | 1.02 | 142 ms |
| Plate | 2.20 | 2.32 | 2.30 | 2.15 | 1.32 | 58 ms |
| Hall | 2.60 | 3.31 | 2.94 | 2.47 | 1.69 | 128 ms |
| Cathedral | 6.00 | 7.76 | 6.69 | 5.48 | 4.09 | 162 ms |
| Cloud | 14.00 | 17.36 | 15.36 | 11.82 | 7.52 | 172 ms |

The 2 kHz column is the asked-for figure to within a few per cent across a fifty-fold
range of decay times, and the 250 Hz column is a fifth to a quarter longer everywhere. That
is what in-loop damping does — it takes energy out of the top and leaves the bottom with
only the explicit gain — and it means the number on the control is a figure for one band
rather than for the tail. Nothing is broken; the control is simply not labelled with the
band it is true in, and ADR-0023 says per-band is the only honest way to quote a decay. The
candidate fix is to calibrate the gain against a stated reference band and say which.

Two measurement mistakes are worth keeping, because both read as results. Captured with the
dry signal in, every reverb preset but one reported no echo density at all: the dry impulse
sets the peak the analyser floors against, so every window of the tail falls under it.
Captured for a fixed four seconds, the long presets lost their low bands entirely, because a
straight-line fit over a decay that has not finished bending fails the r-squared guard — and
one delay preset, whose top end is simply gone, came back with a T60 of 894.84 s at 8 kHz
from a fit through nearly nothing. The bin now captures wet, captures for one and a half
times the decay it is asking about, and throws away any band whose fit is not a line.

What is left: the plugin still holds its old parameter snapshots, now proven equal to the
core table by a test rather than by reading. They go when the parameter write-back is
derived from the resolved settings plus the small annex that says which range and which
division a preset was written in.

### The snapshots are gone

The old table went the way the plan said: the plugin's `Preset` is now the core preset plus
a six-field `Surface` — range, sync, two divisions, two link flags — and `apply` writes the
parameters from the resolved settings through that. Nothing holds a second copy of a figure.

The annex cannot be checked by round-tripping a preset through the parameters, because
writing one needs a host's `ParamSetter` and reading one back needs the parameter objects;
neither exists in a unit test. What can be checked is every way the annex can silently be
wrong, and those are now tests: that every menu choice survives the trip to the core's enum
and back, which catches a variant mapped to its neighbour; that no preset asks for a line
count between the menu's steps or a sweep deeper than its range allows, either of which
loads as a preset that is quietly not the preset. Both were verified by mutation — swapping
two `Channels` arms and rounding a line count the wrong way each fail exactly the test that
should see them.

## The multi-tap pattern was unreachable, and the preset is what found that (R82)

The ticket for Circular Delays said "engine work for this ticket: none" — the sound had been
reached and measured (R72), so what was left was a preset. It was wrong, and in a way worth
recording: **nothing in the plugin had ever called `set_taps`**. Four taps a line, a spine to
place them, a measured PCM70 layout and an ADR about feedback shares, and the only caller was
`--bin taps`. The mechanism existed and the instrument could not reach it.

That is a failure mode the project should expect more of, now that components are measured
one at a time and the chain is assembled elsewhere: a component can be finished, correct and
unplayable. The chain moving into the core (ADR-0044) is what made it visible, because a
preset is now a description of the instrument, and writing one down means naming every
setting the sound needs — at which point the missing ones have nowhere to hide.

**Spacing became signed** rather than growing a second spine or a layout enum (ADR-0046).
Forwards the taps fill the time after the first repeat and the pattern is a train; backwards
they fill the time before it, the base read is the end of the lap, and repeating the lap
repeats the figure. The only difference between a train and a circle is which side of the
base read the pickups sit on, which is one axis, not a mode. Backwards the pans alternate in
the order the taps are *heard*, and tap zero sits centre instead of left — a lap that ends in
the middle is what makes the next one read as the same figure coming round.

The preset, measured through the whole chain by `--bin presets` rather than on a bare delay:

```
  Circular Delays (3 taps, spacing -0.333)
       291.1 ms   balance +1.00    +0.00 dB
       583.9 ms   balance -1.00    +1.47 dB
       875.9 ms   balance +0.00    +0.42 dB
      1167.9 ms   balance +1.00    -8.17 dB
      1459.8 ms   balance -1.00    -7.62 dB
      1751.8 ms   balance +0.00    -8.00 dB
```

Three arrivals a third of the lap apart, hard right, hard left, centre, and the figure
repeats in the same places. The lap costs about 8 dB where the feedback alone is 0.5, or
6 dB: the difference is the in-loop damping, which takes high-frequency energy out of a
broadband impulse on every pass. R72's 6 dB was measured on a bare delay with no damping, so
both figures are right about different things — which is the sort of discrepancy that used to
be invisible and is now one bin away.

Measuring the arrivals needed one correction. Peak height compares a hard-panned arrival
against a centred one as if equal power were a level change, and reads whatever the
interpolator left at a single instant: by that metric the first lap's three arrivals spanned
5.4 dB. By energy over the arrival's window they span 1.5 dB, and the laps are even.

### The audit the preset prompted

R82 found one feature the instrument could not play, so the rest of `dsp-core`'s settings
surface was checked the same way: every public setter against what `Settings::apply_to`
drives, what the three spines drive, and what a parameter reaches. Four things came back.

**Interior taps** (R27) are reachable only from their own tests and `--bin plate`. The
density spine deliberately does not drive them — the measurement said lines are the cheaper
way to be dense — and nothing else was given the job, so the level is whatever `Fdn::new`
leaves. Filed as R84, with deleting the mechanism as a real option: the null result was
about the macro, not about the sound, but a feature nobody can play is not a feature.

**Tap sends** (ADR-0043) are zero on every path from the instrument, because the spine sends
nothing by design and `Settings` builds its pattern from the spine. R85, and a stretch: the
question is not a Send knob but what one axis of sending would mean for a pattern.

**The preset write-back was quietly incomplete.** `Preset::apply` wrote every parameter
except ducking, swell, the limiter ceiling and the output gain, while the module header
claimed four exemptions and listed only the mutes and solos. Nothing was wrong yet, because
every preset left those at base — the first preset that ducked would have been the one to
find it. Now written, and the two defaults that disagreed with the parameters were moved to
match: a duck threshold of 0 dB and a release of 0 ms are not "no ducking", they are ducking
set to numbers nobody would choose.

**`Fdn::set_line_pan` is an override that does not survive the next pan assignment** —
width, separation, line count and topology all reassign every line at once. It has one
caller, a test. Documented rather than removed, since a lopsided field is a legitimate
experiment; what it is not is a setting.

The pattern across all four is worth naming. Components are measured one at a time and the
chain is assembled elsewhere, so nothing in a component's own tests can notice that no caller
exists. Writing a preset is what notices, because a preset has to name every setting the
sound needs. That makes `dsp_core::presets` a coverage check on the settings surface as a
side effect of being a list of sounds.

## The applications are views, and the claim survives them (D11, R70)

Dogfooding wanted the plugin split into a delay, a reverb and a modulator. D11 was closed as
a design note rather than a decision, with the two things that would settle it named: R76's
statement of what the halves actually share, and R53's work making a preset a config. Both
are done, so this is the decision.

**Separate products would have cost the claim.** ADR-0028 says delay and reverb are one
structure walked by one control, and Density walking from a delay to a wash cannot happen
across a product boundary. The claim is only ever tested by somebody turning that knob, so a
split that puts the two ends in different plugins makes it unfalsifiable in the one place it
matters. Three host contracts, three sets of saved state and a preset that cannot travel are
the smaller costs.

So an application is a **view**: one binary, one parameter set, nothing removed. It chooses
which of the four columns are on screen and which families of preset the menu offers, and
that is all it does. Every parameter stays live and automatable whichever view is open —
turn Density up in the Delay view and you still walk into a wash, having only been spared
the gate and the matrix modulation while you got there. ADR-0047.

The column is the unit of the split for a reason worth recording, because it is the second
time the layout model has decided a UI question. The window's height is modelled per column
and a test recounts the model from this source; gating a column leaves it exact, while gating
a section inside one would make every count depend on which application is open. The cost is
visible in the render: the Delay view still shows the network's two modulation knobs, because
they live in the column that also holds the delay's.

A preset's family went into the core, beside the preset, and the first test written against
it failed — correctly. "A delay preset has the delay up" rejects Circulating Delay, which is
a delay made entirely of the network with the delay half silent. That preset is ADR-0028's
claim in one click, and the test now says what is actually true: every preset is audible from
one half or the other, and the family is a fact about the sound rather than a function of the
levels.

What this does not settle is whether a modulation application has a reason to exist beyond a
filtered preset list. R73 is that measurement — whether a multi-voice chorus is already a
position on the density axis — and until it answers, Modulation shows the delay's controls,
because chorus and flange live there today.

## The dual-digital preset plays, and the two trains collide on purpose (R77)

The ticket said to check before writing code, and the check is now one preset literal and
one run of `--bin presets`, which is what R53 was for. It plays. 398 ms at 51 % against
798 ms at 31 %, cross-feed at zero, mono in so both lines hear the same signal:

```
  Dual Digital (398 ms left against 798 ms right, feedback 0.51 / 0.31)
       399.0 ms   balance -1.00    +0.00 dB
       798.9 ms   balance +0.59    +0.11 dB
      1199.3 ms   balance -1.00   -13.44 dB
      1596.8 ms   balance +1.00   -12.25 dB
      1599.6 ms   balance -1.00   -20.25 dB
```

**The ratio is 1:2.005, and that is the sound.** The short side's second repeat lands at
796 ms and the long side's first at 798, two milliseconds apart, so the second arrival is
not one echo but two from opposite sides — the +0.59 balance is the pair, not a leak. Four
laps later they have drifted into separate arrivals again (1596.8 right, 1599.6 left). A
delay set to an exact 1:2 would have the two trains in lockstep forever; two milliseconds of
error is what makes it breathe.

The sides stay independent, which was the other half of the question. Cross-feed is the only
path between them, and a test holds the right channel silent at the left side's own repeats —
with cross-feed turned up to 0.35 it fails, which is the check that the check works.

The arrivals land about a millisecond later than the settings say, and that is the
modulation: 2.5 ms of sweep at 0.18 Hz moves every repeat by up to that much. Which is also
the answer to the ticket's one open question, what "TC2290 modulation" maps to. Depth,
rate, shape and stereo phase are what exist; the 2290's is a shallow slow sweep on the delay
time, so 2.5 ms at 0.18 Hz with the sides a quarter turn apart — about five cents of wobble
at 398 ms, subtle enough to hear as width rather than as pitch.

### The note test became a check

The preset's identity is its figures, and notes were forbidden from carrying any: the ban
was right when a preset was a pile of parameters and nothing could play one, after two notes
quoted mixing times that reproduce under no method available (R52). A preset is a config
now, so a note can be checked against it, and the test scans for `<number> <unit>` pairs and
compares each against the settings in that unit, to half a unit. Measured figures stay out —
a decay time belongs where it regenerates — because what a preset *is* and what it *does*
are different claims. ADR-0048.

## The continuum does reach a chorus, and the sweep's asymmetry is not lost in the noise (R73, R78)

Two tickets that were waiting on each other: whether a multi-voice chorus is already a
position on the density axis (R73), and whether the vintage chorus shapes are worth a
control (R78, which said it was not Ready until something could measure an LFO's curve).

### The region exists, at a size nobody had swept

`--bin chorus` measures the three things a chorus is, rather than asserting any of them:
how many arrivals land in the first 60 ms, how far the energy spreads either side of a
steady carrier in cents, and what is left afterwards.

```
  setting                              n   first   last   spread      far    T60
  Chorus preset (the stereo delay)     1    19.5   19.5     12.5     0.0%   0.01
  network: size 0.25, density 0.15, depth 1.5   6    10.2   32.9     21.0     0.1%      -
  network: size 0.25, density 0.15, no sweep   6    10.2   35.9      1.0     0.0%      -
  network: a small room (size 1.0, 0.8)  58    31.9   59.8      1.0     0.0%   1.31
```

At size 0.25 the lines fall between 10 and 35 ms, which is where a chorus lives, and six of
them with the modulation up spread a 440 Hz carrier by 21 cents — against 12.5 for the
Chorus preset, which is the stereo delay doing it with one voice a side. Without the sweep
the same network spreads one cent, so the spread is the modulation and not the geometry.
The T60 dash is not a missing measurement: the decay is not a straight line, which is what
"no tail" looks like to a Schroeder fit. Grown up to size 1.0 and density 0.8 the same
machine reads 58 arrivals, one cent of spread and 1.31 s of tail, which is a small room.

So the answer is yes, and what was in the way was nothing structural — only that nobody had
swept the short-size end with a short decay. **Symphonic** is that point as a preset.

What it does *not* get is a landmark name beside Slapback and Plex, which is what R73 said
it would earn. `Coord` is density, size and brightness, and a chorus differs from a very
small slapback in none of them: the distinguishing axis is detune spread, which the region
metric does not measure. A landmark would mean a fourth axis, and that is its own decision.

### Skew is one control, and it survives being played

The shapes R78 wants are not entries in a table — "asymmetric sine-ish" is a sine that
rises and falls at different rates — so skew is a warp of the phase rather than a third
waveform, and it applies to both shapes. The warp is the smooth one,
`p + k sin(2 pi p) / 2 pi`, chosen over the obvious piecewise version for two reasons found
by trying it: a breakpoint at the peak moves the zero crossings, so changing skew steps the
delay time, and a breakpoint at a zero crossing puts a corner where the slope is largest.
The smooth warp holds both ends still, so skew can be turned while a note is playing.

The null result R78 feared was that at a few samples of depth a skewed sine and a sine
differ by less than the interpolator's noise. They do not. `--bin lfo`, at 1.5 ms and
0.8 Hz:

```
  shape        skew   peak at       up     down    sharp    flat
  Sine         -0.9     0.353   +23.50    -9.57     28.0    13.5
  Sine         +0.0     0.250   +13.03   -13.16     16.0    16.0
  Sine         +0.9     0.147    +9.51   -23.86     13.0    28.5
```

The first measurement of this said the opposite, and it was the metric's fault. Half-width
around the carrier read 12.5 cents for every skew — a band drawn symmetrically around a
line cannot see an asymmetry by construction. Measuring the two sides separately shows one
of them reaching twice as far as the other at full skew, which tracks the sweep's own
figures. The lesson is the familiar one in a new place: a metric that cannot represent the
effect will report its absence.

## Tri-stereo is a topology, not a feature (R73)

The tristereo layout — voices placed across the field rather than pushed to its edges —
looked like it needed the per-line pan override to become a real setting, since Width is
the only pan control and `set_line_pan` is wiped by the next assignment. It needed
neither. `--bin chorus` prints the field voice by voice, and the answer was in the second
row:

```
  Symphonic, width 1.0 (as shipped)   7.2 +1.00  10.2 -1.00  14.5 +1.00  16.5 +0.45 ...
  Symphonic, 4 lines, width 1.0       7.2 +1.00  14.5 +1.00  21.8 +1.00  29.0 +1.00 ...
  Tri-Stereo preset (four rings)      7.2 +1.00   8.4 +0.50   9.4 -0.50  10.9 -1.00 ...
```

Width alternates: `pan_pattern` puts line 0 hard one way, line 1 hard the other, and the
magnitudes shrink from there, so a wide chorus is two edges and a thinning middle. Worse at
four lines, where the first four arrivals are one line's own repeats and all at +1.00.
Four rings at full separation place each *group* instead — the centres are evenly spaced
by construction — and the lines inside a group are the voices at that place. Eight lines,
not four: a ring per line leaves each group with one voice and the field collapses back to
the edges.

So the preset is the whole change, and the thing that made it findable was a measurement
that prints a balance per arrival rather than a width figure. The only control that had to
exist already did: group separation, which was built for rings in a reverb.

Worth noting what this says about the per-line pan override (#54's sibling in the audit):
it is still an override nothing preserves, and it is still not needed. Two pan questions
have now been answered by the topology instead.

## A single line is a property of the settings, not of the mode (R56)

R56 asked what Mono → Mono should mean to the delay. Before deciding that, it is worth
knowing what is reachable today, so `--bin mono` measures two different claims separately:
how many arrivals land in the summed signal, and how far the two channels are apart before
the collapse — the energy in their difference against the energy in their sum, in dB.

```
  setting                                      n    sides  arrivals (ms)
  Slapback, as shipped                         1    -33.1  115.0
  Slapback, mono -> mono                       1    -33.1  115.0
  the same, Time R unlinked (115 -> 140 ms)    2      0.0  115.0, 140.0
  the same, Offset R at 20 % of the time       2      0.0  115.0, 138.0
  the same, feedback unlinked (0.0 / 0.4)      2    -17.4  115.0, 230.1
  the same, cross-feed at 0.5                  1    -33.1  115.0
  the same, sweep 1 ms, sides a quarter apart  1      0.0  115.2
  the same, sweep 1 ms, sides together         1   -120.0  116.0
  the same, character off                      1   -120.0  115.0
  the same, the network up as well             1    -13.7  115.0
```

**A true single line is reachable, and the mode is not what reaches it.** Equal times,
equal offsets, equal feedback, no sweep or a sweep with the sides in phase, the network
down and character off: that is -120 dB between the channels, which is the same signal
twice. Everything in that list is a control, and none of it is Mono → Mono.

Two things the ticket did not have. The Slapback preset's L and R times are equal now, so
it already lands as one echo — but its sides are 33 dB apart, and **character is where that
comes from**: the tape flavour decorrelates the two sides by design, because two heads are
not the same head. It is one echo and not one line, which is a distinction worth having
words for. And a sweep at the default quarter-turn stereo phase puts the sides fully apart
(0.0 dB) while still reading as one arrival, so the collapse sums two differently swept
copies — a comb, not a chorus. R56 lists Time and Offset as what the mode should override;
stereo phase belongs on that list.

Cross-feed is the one control that changes nothing here, at any value, because mixing a
signal with itself is that signal.

The recipe is now a test rather than a note: `a_single_line_slapback_is_what_these_settings_reach`
fails at -20.9 dB with character at the preset's 0.25, and at -13.8 dB with a sweep.

## The instrument was measuring its own setup, and the residual was two things (R19)

R19's remaining zipper turned out to be two mechanisms wearing one number, and finding that
took fixing the thing that measures it first. Three lessons, in the order they cost time.

**A bin that settles at the wrong place measures itself.** `zipper` held density at
`FIXED_DENSITY` through its settle and then stepped to the sweep's start in the first
measured block, and `glitch` scans from the *second* boundary — so it skipped the jump it
had just created and measured its wake. Scatter's whole reported figure was that wake: 2.13
to 2.33 % of RMS before, the floor after, which retracts the earlier claim that scatter
"never leaves the floor by more than a factor of three". There was no factor of three.

The expensive part is not the inflated number. The artifact does not shrink when the real
mechanism goes, so a correct fix measures as no fix: with both quantisations below removed,
the old bin still read 25.95 % for line diffusion and put the worst boundary 0.101 s into a
sixteen-second sweep. Settled at the sweep's own start, the same run reads 2.04 %. The bin
now reports where each worst boundary landed, and that column does the diagnosis on its own
— pinned to one density at every sweep rate means structural, wandering means ordinary
motion. Every pinned value turned out to be an exact spine crossing: `lines` at 0.142, which
is 4 to 8 lines at 0.1423; line diffusion at 0.200, where `line_diffusion` leaves zero.

**A quantisation that fails silently survives a test suite.** `tap_cubic` is valid from two
samples up, `Allpass::read` falls through to a rounded tap below that, and `update_timing`
floored the scaled delay at one sample. So the bottom 0.7 % of the diffusion axis was read
with exactly the rounding ADR-0041 removed from the rest of it — and the bottom is where the
density macro starts. Nothing errored and nothing failed; setting the floor back to one
sample today still passes all 256 tests except the one written specifically to catch it.
ADR-0041 fixed the rounding it could see, which is the same shape as the entry above it in
this log: the fix for one mechanism built the next one, and the surviving half looked like
the whole.

**And a test can read the right answer for the wrong reason.** The ring test predicted
circulating taps at cumulative *bare delays*, which equalled cumulative loop lengths only
while a zero-gain diffuser chain was bypassed. Making the chain the pure delay it always
was put eight samples a hop between them, and by the fourth lap the prediction missed by
more than the test's window was wide. `--bin topology` printed the same prediction and had
the same latent error. Both sum loop lengths now. The test did not break — it stopped being
accidentally right, which is only visible when the accident ends.

Two smaller retractions. The cost figure first quoted for running the zero-gain chain,
1.54x, came from `measure`'s denormal benchmark, which times a single ten-second run per
invocation; run across two builds it reports 1.39x on a configuration whose hot path is
byte-identical, so it cannot support a cross-build throughput claim and supports the
denormal ratio it was written for. Measured instead with both paths in one binary, the added
work is 2.7 ns per stage per sample, linear from 4 to 64 stages, which is about 108 ns/sample
at the most stages zero diffusion can reach. And the first version of the zero-gain branch
wrote before reading, making it the same filter a sample shorter than the path it stands in
for — a branch that was itself a discontinuity at the boundary it existed to remove. It
passed every test then in the suite; the test that catches it is one of the two added here.

What R19 now says: away from the knee the residual is ordinary per-block motion, scaling
linearly with rate, and the smoother the ticket asked for does fix it — a 0.02-wide density
jump through a 150 ms block-rate smoother falls from 144.58 % of RMS to 1.18 %, and that
jump, not a sweep, is the case worth smoothing. The ticket's own caveat named the right
region and the wrong mechanism, and understated it: starting a sweep above the knee at 0.21
drops line diffusion's worst to 2.56 % on a sixteen-second sweep, where the 0.05 start it
tried still crosses the knee and left 18.91 % standing.

## Sizing the density limiter meant measuring the right event, and not across a cliff (R19)

With both quantisations gone the last of R19 is a smoother, and choosing it turned up two
things worth keeping.

**A sweep is the wrong case to size it against.** The tall steps are not in a sweep at all;
they are in a jump, which is what a knob release, a typed value and a preset recall all do.
Four jumps measure 99 % to 285 % of output RMS unsmoothed, against the 1.95 % a sixteen
second sweep now manages. Sizing a limiter against the sweep would have fitted it to the
quietest case the control has.

**And the first attempt measured a cliff.** Every jump in it crossed density 0.5356, where
`lines` steps from 8 to 16, restarting lines from zero state. The output is not a sine while
the network re-settles, so the recurrence predictor is meaningless there, and the table came
back non-monotonic and physically absurd: the *fastest* smoothing scored 821 %, worse than
no smoothing at 179 %, and three rows disagreed about which limit was best. That is R80
showing through, an order of magnitude above anything a limiter on density can do, and the
limiter only changes when it happens rather than how loud it is. Confined to jumps inside one
line-count band the measurement is monotonic and the choice is obvious. `lines` steps at
0.0025, 0.0300, 0.1423 and 0.5356, and the jumps are now a named constant in `zipper` with
that written next to them.

The useful general shape: when a measurement comes back non-monotonic in its own parameter,
the first suspect is that the thing being measured is not the thing that dominates. It was
true of the settle two entries ago and it was true again here, one cliff further along.

What the measurement then said is that a limit on the **rate** beats nice-plug's
`SmoothingStyle::Linear`, which ramps over a fixed time. A fixed time makes the per-block
step proportional to the jump, so it weakens exactly where the problem is worst: 1.67 % on a
0.02 nudge and 20.52 % on a 0.35 jump at `Linear(200 ms)`, against 8.95 % and 15.77 % at one
axis a second — better on the smallest move, worse on everything larger, and it spends all
200 ms on every move however small. At one axis a second a nudge arrives in 19 ms and the
whole axis takes a second.

Both laws are rows in `--bin zipper` now, rather than a comment quoting the rejected one.
That is the rule and it earned itself here twice over. The figures moved when they came out
of the scratch harness and into the bin — the 0.35 jump at one axis a second went from
11.53 % to 15.77 %, which is a third — so a comment would have frozen a version of them that
nothing regenerates. And measuring the alternative rather than asserting it is what turns
"a fixed time lets the step grow with the jump" from a plausible sentence into the 5.48 to
65.05 % spread that `Linear(50 ms)` actually has.

ADR-0049 and ADR-0050 carry the decisions. R19 closes with three changes — the instrument,
the two quantisations, and the limiter — of which only the last is what the ticket asked for.

## The line ceiling was re-voicing the axis it was supposed to be a budget for (R19)

`Lines (Max)` is documented in two ADRs as a CPU budget and not a sound control — ADR-0005
says "the spine makes its whole journey within whatever ceiling is set", ADR-0031 repeats it.
The code took the spine's span from the *ceiling*, so the journey it made was a different
one at every setting:

```
  before                                              after
  ceiling  2:  1->2 at 0.2302                         1->2 at 0.0026
  ceiling  4:  1->2 at 0.0369,  2->4 at 0.4381        0.0026, 0.0300
  ceiling  8:  1->2 at 0.0090,  2->4 at 0.1067, ...   0.0026, 0.0300, 0.1423
  ceiling 16:  0.0026, 0.0300, 0.1423, 0.5356         unchanged
```

Four lines arrived at density 0.030 with the ceiling at 16 and at 0.438 with it at 4 — a
factor of fifteen. At a ceiling of 2 the instrument stayed on a single line until density
0.230. So lowering the ceiling to save CPU stretched the sparse end of the axis across most
of the knob, which is a voicing change and the opposite of what the documents promise. The
span now comes from `MAX_LINES` and the existing clamp does the capping, so a lower ceiling
truncates the top of the journey and leaves the delay end identical at every setting.

Two things worth keeping about how this was found and checked.

**The claim was in prose in two ADRs and in no test.** Mutating the span back to the ceiling
fails exactly one test, the one written for it; the other ten density tests pass. Every test
there asks about one spine at one ceiling, and nothing compared two ceilings to each other,
which is the only question that can see this. The same shape as the sub-two-sample dead zone
one entry ago: a property that holds at the default and fails elsewhere is invisible to tests
that only ever use the default.

**It was not reachable from the density axis either.** At the default ceiling the span is
already `MAX_LINES`, so nothing about the instrument as shipped changes, and no measurement
that sweeps density at the default could have found it. It took comparing ceilings, which is
a thing the measurement bins did not do because the documents said there was nothing to see.

Three presets moved, all of them ones that set a ceiling below sixteen. Symphonic is the
intended effect: density 0.15 under a ceiling of 8 now gets eight lines, as it would under a
ceiling of sixteen, and its echo density rises accordingly. Circulating Delay and Tri-Stereo
moved by under one per cent although their topology overrides the count to the ceiling either
way, so their final line count is the same before and after. That one is not explained yet.
Ruled out so far: `Settings::apply_to` is idempotent, and `set_lines` leaves the same delays
and loop lengths whichever count it grows from. What is left is per-line state written while
the spine's count was active and not rewritten by the `set_lines` that follows it — the
order-dependence `apply_to`'s own header warns about. It is pre-existing, this change only
perturbs it, and it wants its own ticket rather than a guess here.

## Growing the line count left the stereo field built for the count before it (R87)

Filed off the back of the ceiling change, and filed wrong. The report said two presets had
moved although their final line count was identical, listed `Settings::apply_to` being
idempotent and `set_lines` preserving delays as ruled out, and left the cause open. Both of
those checks were run with a `prepare` after the settings, which is exactly what hides this,
so neither ruled anything out.

The cause is that `reassign_pans` was called by `set_pan_spread`, `set_group_separation` and
`set_topology`, and not by `set_lines`. Pans are assigned across the *active* lines, so
growing the count left the new lines holding whatever pan they last had.
`Settings::apply_to` walks straight into it for every topology except `Scatter`: it resolves
the spine, sets the stereo field, and only then overrides the count with the ceiling.

Three things about this were only visible from the right angle.

**A `prepare` afterwards hides it**, because `Fdn::prepare` rebuilds all sixteen lines and
re-applies what it must. Every scratch probe that called `prepare` after the settings — the
isolation harness, the bisect over the spine's six setters, the idempotence check — came
back clean, and each clean result was evidence about `prepare` rather than about the bug. The
useful move was to stop probing and compare the three orders of new / prepare / apply_to side
by side, which separated them in one run.

**The plugin has it too.** The first write-up said the shipped instrument was safe because
the plugin prepares and the measurement bin does not. That is backwards: the plugin prepares
once at `initialize` and then resolves settings every block, so its state is the same
settings-after-prepare one the bin has. "The tool is wrong and the product is fine" was a
comfortable conclusion reached by not checking the product.

**Nothing guarded it.** Removing the fix fails exactly one test, the one added with it; 210
others pass, `every_setting_survives_a_second_prepare` among them — that test asks whether
`prepare` restores what it rebuilds, and the gap was in the setter that rebuilds without
preparing. Three for three now on this shape: a property that holds on the default path and
fails off it, with every existing test on the default path.

Only Circulating Delay moves in the end. Tri-Stereo, the other preset named in the bad
report, was already correct once the span law was fixed.

## The top line-count crossing stays, and echo density was the wrong instrument to ask (R88)

R88 asked whether the 8 -> 16 crossing at density 0.5356 could go. It is a structural click
in the middle of the range anyone plays, and the table that prompted the question put eight
lines and sixteen inside one standard deviation of each other on echo density, mean density
and mixing time, averaged over six mode layouts. Removing it looked close to free.

It is not, and the reason is that echo density cannot answer this question. Re-run at T60 of
2, 4, 8 and 12 seconds, every figure in that table is the same to three decimals:

```
    T60   lines   d@50ms            mean 0.5-3s
    2 s   8      0.896 +/- 0.084    1.001 +/- 0.005
          16     0.920 +/- 0.050    1.005 +/- 0.008
   12 s   8      0.897 +/- 0.085    1.005 +/- 0.004
          16     0.921 +/- 0.051    1.006 +/- 0.004
```

Echo density is an arrival count in the time domain and does not move with decay at all. What
line count buys a long tail is **modal** density in the frequency domain, and the crate
already states that bound: `util::min_total_delay_secs`, Jot's 0.15 * T60. Against it,

```
      T60     bound      8 lines            16 lines
    4.0 s   0.600 s    0.752 s ( 1.25x)    1.476 s ( 2.46x)
    8.0 s   1.200 s    0.752 s ( 0.63x)    1.476 s ( 1.23x)
```

so eight lines fall under the bound partway up a Decay control that runs to twenty seconds,
and capping the spine at eight would take every long decay with them. The cost it would save
is real — 387.61 against 774.54 ns/sample, 2.00x, measured with both counts interleaved in
one process rather than across two builds — but it is the price of the modes.

Answered and not planned. The click is worth removing and the count is not the way: that is
R80's dyadic layout, which retires all four crossings instead of one. Reaching sixteen
earlier was the other option and is worse twice over — it moves the click into the sparse end
where single echoes are distinct, and it doubles the cost across most of the axis.

The lesson is about choosing the metric, not the line count. Six layouts, four densities and a
standard deviation on every figure made that table look conclusive, and it was precise about
a quantity the question did not turn on. A null result from the wrong instrument reads exactly
like a null result.

Two notes left behind. `eight_lines_stop_satisfying_the_mode_density_bound_inside_the_decay_range`
pins the reason the ceiling is sixteen, so capping it now fails a test. And the bound is not
in fact satisfied at the top of the Decay range by any line count — sixteen lines at the
default size cover about ten seconds of the twenty the control offers — which ADR-0031
anticipated when it said long decays need longer lines rather than more of them. That is its
own ticket.

## Which side of a tremolo pulses deeper is a fact about the delay time (S5)

The tremolo went in with two positions, mirroring the gate's: `Input`, ahead of the dry
split, so the dry heard under the effects pulses with them; and `IntoEffects`, on the effect
feed alone, leaving the dry steady underneath. The structural difference is small and exact —
`fed` is copied from `dry`, so `Input` reaches the effects as well, and the *only* thing that
changes is whether the dry term in the output mix has been through the tremolo.

The first test written for it asserted the obvious consequence: with half the dry in the mix,
the position that also pulses the dry should pulse deeper. It failed. `Input` measured 0.235
and `IntoEffects` 0.365, the wrong way round by half as much again.

The explanation is not about the positions at all. A tremolo in front of a delay sends a
pulsing signal into it, and the repeat comes back a delay time later still pulsing. Where that
lands against the tremolo's own cycle decides whether it reinforces the dry's pulse or fills
its troughs, and at the engine's default 50 ms against an 8 Hz tremolo it is 0.4 of a period —
next to the null. `--bin trem` sweeps it:

```
  delay only          periods    Input   Send
    31.25 ms            0.25      0.967   0.802
    62.50 ms            0.50      0.200   0.286
   125.00 ms            1.00      0.999   0.664
   187.50 ms            1.50      0.231   0.351
   250.00 ms            2.00      0.999   0.636
```

At a whole period the two pulse together and the dry's survives nearly intact; at half a
period they oppose and most of it cancels, and the position with the *steady* dry is the
livelier of the two. The ordering reverses twice inside one sweep. Opening the network moves
the figures again, because a tail is a low-pass on the envelope, and it reverses most of them.

So the test was rewritten to measure the structural claim with the wet path silenced, where
the only difference left is the one being asserted, and a second test pins the reversal
itself at one period and at half of one. Both catch a swap of the two positions; neither
would have caught it at 50 ms, where the two happen to sit close together.

The general shape of this is familiar from R88: a measurement taken at one operating point,
confidently read as a property of the thing rather than of the point. The difference is that
here the default operating point was the worst one available, and the first number looked
plausible enough to write a test around.

## A position enum was the wrong shape for where a module sits (R90)

The tremolo arrived with a `TremAt` enum — Off, Input, IntoEffects — which is how an insert
usually says where it is. It lasted one measurement. Asked which position pulses deeper, the
answer was neither: it depends on the delay time, because the tremolo's period beats against
the delay's. A sweep at 8 Hz, depth 1.0, mix 0.5, reading pulse depth off the output:

```
  periods   direct 0   direct 1
   0.25       0.802      0.599
   0.50       0.286      0.125   <- null
   0.75       0.813      0.600
   1.00       0.664      0.748
   1.25       0.844      0.615
   1.50       0.351      0.143   <- null
   2.00       0.636      0.732
```

The test that asserted a position was "deeper" had to go. What replaced it asserts the null,
which is the part that survives: at a half period the repeat arrives in the trough and cancels
what the direct path is doing. That holds for both columns, which is the second thing the
measurement corrected — the expectation was that with the tremolo's direct output silenced the
figure would be flat against delay time, and it is not. The delay's feedback repeats interfere
with *each other*, so the nulls appear whether or not the tremolo is heard directly.

Two positions were never enough anyway. The enum could say the tremolo feeds the effects but
not that it feeds the delay and not the reverb, and a third module would have needed a third
variant and a rule for each pair. Replacing it with a feed per source-destination pair says
every position the enum could say, plus every one it could not, and says them as continuous
gains rather than as a switch — which is what ADR-0029 asks of anything that looks like a mode.
The matrix is triangular, so a feed only ever runs forward, and nothing can route a loop
between two modules that each hold delay.

The cost is honest and worth recording: the dry path is outside the matrix, so `Mix` still
blends against the raw input. The old Input position, where what you hear underneath also
pulses, is now only reachable at Mix 1.0. `In -> Out` was added as the dry's own feed, but it
scales the dry *before* the blend, so at Mix 1.0 the dry is still gone. Two controls over one
path is a play-testing question, not one the chain settles.

Solo went at the same time. A mute on every send and every output says what solo said — hearing
one path alone is every other path muted — without a second control that can contradict the
first, and `audible_halves` lost the rule about which of the two wins.

## The continuum reaches a chorus but not a flange, and a clamp is why (R90, ADR-0053)

ADR-0053 made the Modulation front end FDN-backed on R73's evidence, and left the Flange
preset unplaced with a note that nobody had measured whether the network reaches a flange
before it is re-cut or dropped. `--bin flange` is that measurement, and the answer is no.

**A flange is a comb and a chorus is not**, which is what makes the two separable without
deciding by ear. One delay summed with the dry gives `H(f) = 1 + g·e^(-j2πfτ)` — notches
every `1/τ`, deep in proportion to `g`. Several delays at different lengths give several
combs that do not share their notches, and the sum is ripple. So the question is whether one
coherent comb exists, measured as how much of the log-magnitude spectrum is a sinusoid at
period `1/τ`.

```
  setting                                    first  coherence    tau ms  depth dB
  Flange preset (the stereo delay)            2.98      0.983      3.00      18.6
  Chorus preset (the stereo delay)           17.96      0.777     17.96      22.5
  Symphonic preset (the network)              7.67      0.432     12.30      13.4

  network: size 0.25, density 0.00           13.83      0.697     13.87      14.2
  network: size 0.25, density 0.05           10.48      0.551     10.49      14.6
  network: size 0.25, density 0.15            7.67      0.383     12.30      13.7
  network: size 0.25, density 0.35            8.31      0.375     21.91      13.9

  network: one line, size 0.10 (clamped)     13.83      0.697     13.87      14.2
  network: one line, size 0.01 (clamped)     13.83      0.697     13.87      14.2
```

The network's best case is one line at minimum size: coherence 0.697 against the preset's
0.983, and a comb at **13.87 ms** where the flange's is at 3.00. That is 72 Hz between
notches against 333 Hz — a resonator, not a flange, and the distance is not a tuning
problem. `Fdn::set_size` clamps size to a floor of 0.25, which the last two rows demonstrate
rather than assert: asking for 0.10 and for 0.01 returns the 0.25 row to the digit. There is
no setting that makes the network shorter. Density only makes it worse, as the theory says
it must — each line added is another comb that does not agree, and coherence falls from
0.697 to 0.375 as the count rises.

So the boundary between the two front ends is now measured from both sides. The network
reaches a chorus, and a better one than the delay (R73: six voices and 21 cents against one
and 12.5). It does not reach a flange, and cannot. **Chorus is a position on the density
axis; flange is a property of a short delay**, and ADR-0028's one structure does not cover
both.

### The instrument was wrong twice, in the same direction

Worth recording, because the failure is a general one and it looked like a result both
times. The first two versions autocorrelated the log spectrum and took the largest peak.
Neighbouring bins of any spectrum correlate, so the autocorrelation falls away monotonically
from lag zero and its maximum is whatever lag the search starts at. Both versions read the
Flange preset — 3 ms, a 333 Hz comb, unambiguous — as a period of tens of milliseconds,
which was the search floor and nothing else. Detrending with a moving average moved the
number without fixing the cause.

What fixed it was projecting onto a cosine at each candidate delay instead: a smooth trend
is orthogonal to every candidate, so there is no shoulder to beat. The check that it works
is `the_instrument_finds_a_comb_it_was_given`, which feeds a synthetic comb and requires the
delay back within 5 %, and `several_delays_at_once_cohere_far_less_than_one`, which requires
five delays to score well under one. Neither existed for the first two versions, and both
would have failed them. A measurement instrument needs a known-answer case before its
unknown-answer output means anything — the first table above was already written out and
read before the 85 ms figure gave it away.

## A front end is a chain over the core, which is what unblocks Micropitch (R90, ADR-0053)

`--bin micropitch` set out to settle which front end the preset of that name belongs to, since
it spanned three: `delay_ms` at 12 and 18 ms, `micropitch_mix` at 1.0, and a `mix` of 0.45
across the pair. It found an obstruction first.

```
  setting                                           width dB
  Micropitch preset, as it ships                        -7.8
  the same, detune off (the delays alone)               -6.1
  the same, carrier level at 1 ms (detune alone)        -7.7
  the same, neither (the floor)                       -152.0

  the component alone, nothing feeding the wet bus    -232.9
```

`Engine::process` hands the detuner the summed wet bus — `trem + delay + late` — and the dry
is the one path the inserts never touch, so inside the chain the component can be fed by the
tremolo, the delay or the network and by nothing else. The last row is that as a figure: with
nothing carrying it the output is the mono dry at -232.9 dB, however wide its own mix is set.
A front end that was a *view of `Engine`* showing only the detuner would therefore have no
signal path at all.

The resolution is that a front end need not be a view of `Engine`. Tremolo and Micropitch
assemble the primitives they need from `dsp-core` and nothing else, which is how `--bin
cents` and `--bin trem` already drive those components — they take a sample pair. `Engine` is
one particular chain, and those two are not positions in it; a view of it would carry an FDN
that neither uses. So the suite's shared unit is the **core**, not the engine, and ADR-0053's
title says so.

With the obstruction gone the original question is just flavour, and the answer is that the
offset is not the effect: a level 1 ms carrier reaches -7.7 dB of width against the shipped
preset's -7.8. The detune is the preset; the 12/18 ms asymmetry is a delay's, and worth
keeping there rather than dropping.

### Two notes on method

A spectral-swing column was tried alongside width and removed rather than published. It read
within half a dB across every row *including the floor*, because the control still had a 1 ms
carrier making a comb of its own: it measured notch depth where the difference between a 12 ms
delay and a 1 ms one is notch spacing. A statistic that cannot separate the floor from the
effect is not evidence.

The structural test took three attempts to mutation-check, and the first two passing looked
like a strong test when it was a masked mutation. `without_a_carrier` sets both
`input_to_delay` and `delay_level` to zero, and either alone silences the path, so removing
either changed nothing. Only removing both restored the carrier, and then the test failed as
it should at -7.2 dB against a bar of -100. An over-determined precondition cannot be
mutation-checked one line at a time, and a mutation that passes is a fact about the mutation
until it has been shown to change the thing under test.

## The first front end that is not a view of the engine (R90, ADR-0053)

ADR-0053's keystone was never the design, it was whether one crate can export several
plugins at all: if it cannot, the suite is a fork per product and the record is worthless.
It can. `nice_export_clap!(BitShopLab, tremolo::BitShopTremolo)` and the VST3 equivalent
compile, and the built bundles carry both identities — `dev.reverb-lab.fdn-delay` and
`dev.reverb-lab.tremolo`, "Reverb Lab FDN" and "Reverb Lab Tremolo" — in one 12 MB binary
per format rather than two of them.

Tremolo went first on purpose, because it proves the harder half of the record at the same
time. It is a chain over `dsp_core::Tremolo`, a dry path and an output gain: six
parameters, no FDN, no stereo delay, no feed matrix. A *view* of `Engine` showing only the
tremolo would still have carried every one of the engine's parameters, since the tremolo is
an insert in that chain rather than the whole of one, and
`the_tremolo_front_end_owns_only_what_it_uses` is that difference as a test — it reads the
parameter map and requires exactly the six.

### Searching a bundle for a class ID finds nothing, and that is correct

Worth writing down because it looks like a failed build. Both CLAP IDs and both plugin names
are findable as text in the bundles; neither VST3 class ID is. `nice-plug` exposes
`PLATFORM_VST3_CLASS_ID`, which on Windows is `VST3_CLASS_ID` with the bytes reversed within
the GUID's fields, so the literal never appears. The names being present is what shows the
factory carries both plugins.

That transform also decides what the identity test may assert on. It checks the
untransformed `VST3_CLASS_ID`, which is sound because a permutation is injective: two IDs
that differ before it differ after it. The test exists because `nice_export_clap!` refuses
duplicate CLAP IDs itself but nothing checks the class IDs, and a collision there is the one
mistake a host will not forgive — a project stores the class ID, so the wrong plugin loads
into a session somebody mixed with the other.

Four front ends remain, and the engine-backed three are the real work: Delay, Reverb and
Modulation still share one parameter set, the feed matrix is still there, and the presets
are still one flat global list. What is settled is that the packaging holds.

## Micropitch becomes the front end it could not have been as a view (R90, ADR-0053)

The second core-backed front end, and the one the earlier measurement said had to be built
this way. Inside `Engine` the detuner sits on the summed wet bus — `trem + delay + late` —
and `--bin micropitch` read it at -232.9 dB with nothing feeding that bus, however wide its
own mix was set. A view of the engine showing only the detuner would have had no signal
path at all. A chain over `dsp_core::Micropitch` has one by construction, the component
taking its input directly.

Three parameters: cents, mix, output gain. The mix is the **component's own**, not a second
blend stacked over it — `set_mix` already means how much of the detuned signal replaces the
dry, so a plugin-level dry/wet here would be two controls over one path, which the engine's
`Levels::input_to_out` is already a standing question about. One control, and it belongs to
the component.

The 12 and 18 ms delays the Micropitch *preset* also sets are deliberately absent. The same
measurement found a level 1 ms carrier reaching -7.7 dB of width against the shipped preset's
-7.8, so the offset is the delay's flavour rather than the effect, and it stays with the
delay front end.

### The identity test moved out of the front end that happened to be first

It was written in `tremolo.rs` when there were two plugins, which was the wrong home the
moment there were three: the claim is about the set, and a test owned by one member has to
be found and extended by whoever adds the next. It now sits in `lib.rs` with the exports it
guards, and asserts its own list length, so exporting a fourth front end without listing it
fails loudly instead of passing vacuously over three.

Both halves were mutation-checked. Giving Micropitch the tremolo's class ID fails naming
both plugins — "Reverb Lab Tremolo and Reverb Lab Micropitch share a VST3 class id" — and
dropping an entry from the list fails on the count.

Two of five front ends are done, and they were the two that do not touch `Engine`. The
remaining three are the work: Delay, Reverb and Modulation still share one parameter set of
seventy-eight, the feed matrix is still there, and the presets are still one flat global
list of twenty-two.

## A preset's identity stops being its name, and the cut is surveyed (R90, ADR-0053)

ADR-0053 asked for a preset to belong to a front end rather than to a global list, and named
`Surface::for_name` as the thing to kill first. It matched the display *name* against string
literals with a `_` arm, so renaming a preset in the core dropped it to the default range,
divisions and link flags — wrong controls, and no failure anywhere. Ten of the twenty-two
depended on that match. Nothing was broken yet: every arm named a real preset and no preset
was missing one it needed.

Core presets now carry a `PresetId`, and the surface is chosen by an exhaustive match on it.
A rewording is harmless, and because there is no catch-all, a preset added to the core stops
`dsp-plugins` compiling until somebody decides what it looks like:

```text
error[E0004]: non-exhaustive patterns: `PresetId::Shimmer` not covered
124 ~             PresetId::Shimmer => todo!(),
```

The twelve presets written in the defaults are listed explicitly rather than left to a
catch-all, which is what buys that error. `every_identity_is_spent_exactly_once` covers what
the match cannot: the match checks every id is *handled*, not that every id is *used once*,
and two presets sharing one would both take the first one's surface.

### What the cut actually looks like

Before writing an ownership test, the levels were surveyed rather than assumed, and the
result is why ADR-0053 says presets must be re-cut rather than re-tagged.

```
  preset               family        in>del   in>rev     late   delay
  Bucket Brigade       Delay           1.00     1.00     0.18    1.00
  Dual Mono Delay      Delay           1.00     1.00     0.45    1.00
  Tape Echo            Delay           1.00     1.00     0.12    1.00
  Dotted 8th (sync)    Delay           1.00     1.00     0.25    1.00
  Circulating Delay    Delay           1.00     1.00     1.00    0.00
  Symphonic            Modulation      0.00     1.00     1.00    0.00
  Tri-Stereo           Modulation      0.00     1.00     1.00    0.00
  Chorus               Modulation      1.00     1.00     0.00    1.00
  every Reverb preset  Reverb          1.00     1.00     1.00    0.00
```

One direction is clean: **no reverb preset uses the delay**, all seven of them, which is what
lets a Reverb front end carry no delay controls rather than carrying them set to zero.
`no_reverb_preset_reaches_for_the_delay` holds that.

The other direction is not, and no test pretends it is. Four delay presets use a little of
the tail, and `Circulating Delay` is *entirely* the network — delay silent, late at unity —
so by engine it belongs to the reverb front end while by name and intent it belongs to the
delay. ADR-0053 keeps plex inside the reverb plugin, which decides it on engine grounds, but
a preset called Circulating Delay appearing in the reverb's menu is a product question and
is left open rather than guessed.

Flange moved from Modulation to Delay, which is the one reclassification already settled:
the network cannot reach a flange, its shortest comb being 13.87 ms against the preset's 3.00
with size clamped at 0.25.

Two of the remaining mismatches are the Modulation family splitting across both engines —
Symphonic and Tri-Stereo on the network, Chorus on the stereo delay — which the earlier
entries already record.

## Circulating Delay stays with the delay, which decides what the Delay front end must show (R90, ADR-0053)

The survey left one preset undecided. `Circulating Delay` runs entirely on the network —
`delay_level` at zero, `late_level` at unity — so by engine it belongs to the reverb front
end, while by name and intent it is a delay. It stays with the delay.

That is a decision about intent over engine, and it is not free. A preset you can load but
cannot adjust is worse than one in the wrong menu, so the Delay front end has to expose the
controls this preset varies away from the base settings:

```text
  density 0.1        the plex position on the delay→cloud axis
  size 1.6           how far the taps walk
  decay_secs 4.0     how long the circulation lasts
  tone 0.7           the decay colour
  late_level 1.0     the network as the audible path
  late_input_focus   one injection point rather than two
  lines 8            how many taps there are
  topology PingPong  the ring that makes them walk
```

The first five are controls the Delay front end should have regardless. **Density most of
all**, because ADR-0028's claim is that delay and reverb are one structure and Density is
the control that walks it: a Delay plugin without Density would deny the thesis the project
is built on, and the plex region is exactly where that walk becomes audible. So keeping this
preset costs nothing that was not already owed.

The last two are the open part. Line count and topology are the network's own detail and are
not obviously front-panel controls for a delay, which would leave this preset loading with a
ring it cannot be moved off. Either they appear in the Delay front end, or they are accepted
as preset-level structure that the panel does not reach — a narrower version of the same
question the Micropitch preset raised, and not one to settle before the front end exists.

What this does settle is that the Delay front end is a view of `Engine` and not a stereo
delay with extras. Three of the five front ends are views of the engine, two are chains over
the core, and the line between those two kinds is now drawn by evidence in both directions
rather than by taste.

## The parameter set is factored before a front end is built on it

The Delay front end needs its own parameter set, and there were three ways to get one: write
`DelayParams` fresh, reuse `LabParams` whole, or factor it into groups each front end
composes. The cost of the third was measured before choosing it — 346 parameter access sites,
a 197-line resolve path, eight state fields on `BitShopLab`, `editor.rs` at 1948 lines — and
chosen anyway, because the first silently duplicates every range, default and formatter, and
the second hands the host 78 parameters for a plugin that uses 45.

The method mattered more than the choice. A factoring that renames a parameter breaks every
saved session and automation lane in every DAW that ever loaded the plugin, and nothing in
the build catches it. So the first commit of the sequence was not a refactor at all: it was
`the_host_sees_exactly_these_parameter_ids`, pinning all 78 as a literal array, landed ahead
of the change it guards. It lists them rather than counting them, because a count cannot tell
a rename from a reorder — and a count alone was what let `Surface::for_name` drift.

`#[nested]` without `id_prefix` inlines a child's fields without prefixing their IDs, which
is the whole reason this works; the guard proves it rather than taking the derive's word for
it. Mutating `dtimel` to `dtimeL` inside the deepest group fails the test and names the
parameter, and the list it prints shows the IDs flat — `dtimel`, not `early.dtimel`.

Eight groups, 78 parameters, eight commits, the guard green at every step. What is left in
`LabParams` is the editor state, the persisted application and eight nested fields.

Two things went wrong and both were caught by machinery rather than by reading. The routing
extraction swept up a line the previous group had inserted inside the range being cut, and
failed as a missing field. And two comments were left stranded above whichever group default
followed them — the costlier being the one carrying the 29.9 % against 29.6 % peakiness
measurement that explains why late modulation is a parameter at all, which had come to sit
above the gate. Line-addressed extraction moves code safely and comments carelessly: the
code either compiles or does not, while a comment attached to the wrong control still
compiles and now tells a lie. Worth grepping for comment blocks above a group's `default()`
after any move of this shape.

## Line count and topology appear in the Delay front end, which settles the open part

Grouping "everything behind the delay" as one `LateGroup` was the wrong boundary, and
building the Delay front end is what showed it. Composing that group whole would have handed
a delay plugin fifty-seven of the seventy-eight parameters — worse than the forty-five
estimated — because eleven of its eighteen are the network's own detail: predelay, input
focus, the two modulation depths and rates, ring amount, group separation, width, freeze and
mute.

So it splits into the seven controls that walk the one structure and the eleven that are
detail. Five of the seven were already owed on ADR-0028's argument. The other two, line count
and topology, are the part the Circulating Delay entry left open, and they go in: a preset
that loads with eight lines and a ping-pong ring which the panel cannot move off is worse
than a panel carrying two controls more than it strictly needs. That is the "they appear"
outcome rather than the "preset-level structure the panel does not reach" one.

The Delay front end therefore lists forty-six parameters: the delay's twenty-nine, the
output's six, the dynamics' four and these seven. A group that no front end can own in part
is doing half the job of being a group, which is the general lesson — the boundary has to be
drawn by what composes it, not by what the signal chain happens to call a stage.

## The Delay front end is built, and its own test moved the group boundary twice

The plan was four groups: the delay, the continuum, the dynamics and the output, forty-six
parameters. The front end's own check refused it before it ever ran in a host.

`no_delay_preset_needs_a_group_the_panel_hides` compares every Delay-family preset against
`Settings::base()` for each setting the held groups cover, because a front end may only write
parameters the host registered — `GuiContext::raw_set_parameter_normalized` matches the
pointer against the registered set and its `None` arm is a debug assertion, which was checked
in the wrapper rather than assumed. Five mismatches across three presets:

```
  Dual Mono Delay    group separation 1.0 against 0.0
  Tape Echo          send 0.25 against 0.0
  Circulating Delay  predelay 0 against 20 ms
  Circulating Delay  late input focus 1.0 against 0.0
  Circulating Delay  late mod depth 0.0 against 0.15
```

Every one of those would have loaded quietly wrong: the preset would appear to apply, and
four or five of its settings would silently keep the Lab's defaults. Nothing in a host would
say so, and nothing in a build either.

What the list says is that the boundary was still drawn in the wrong place, for the second
time. `delay_send` is not part of the feed matrix ADR-0053 deletes — it is taken from the
delay ahead of its own level, so a DAW chain cannot express it, and it belongs to the delay.
The other four are not the network's interior either: pre-delay, injection point, the
modulation pair and ring separation are *how a delay places and feeds a tail*. So `TailGroup`
splits out of `LateGroup`, which keeps the six that really are interior — the two matrix
controls, ring amount, width, freeze and the mute.

The Delay front end is therefore five groups and fifty-two parameters, not four and
forty-six. It holds the other twenty-six at their defaults and shows none of them.

Two things worth keeping from how this went. First, the useful form of that test collects
every mismatch and reports them together: the first version asserted field by field and
stopped at Circulating Delay's pre-delay, which would have led to one more round of this for
each of the remaining four. Second, the first mutation check of the identity test passed —
the Delay was given the class ID `ReverbLabFDN0001`, which is not the Lab's. The Lab's is
`RvbLabFdn4Delay1`. A mutation has to be the mistake you are actually guarding against, and
a plausible-looking wrong value is not it; with the real one the guard failed and named both
plugins.

`cargo xtask bundle` writes `dsp-plugins.clap` and `dsp-plugins.vst3`, not
`dsp_plugins.*` as CLAUDE.md and README both said. Four CLAP ids and four names are present
in both binaries: one crate, one build, four plugins.

## Three panels nobody had ever drawn, and both of their window sizes were wrong

`cargo xtask render` walked `Application::ALL`, which is the Lab's four columns. ADR-0053
then gave Delay, Tremolo and Micropitch panels of their own, and nothing in the project could
draw any of them — the same shape of gap as ADR-0021's tofu boxes, reopened by the split
rather than by a dependency. Their layouts compiled and their parameters were checked, and no
picture of any of them had ever existed.

Closing it took the move that closed it the first time: `ui` is handed a `baseview::Frame`
that wraps a live window and cannot be built off one, so each panel's body comes out into a
`panel(ui, params, setter)` the way `editor::layout` did. The two-pass dance moves into
`frame_with`, every panel runs through it, and `FrontEnd` names the three.

Both of the first two window sizes were wrong, and the first render said so immediately:

```
  delay      asked 940x700    needed 1120x1140
  tremolo    asked 420x260    needed  264x358
  micropitch asked 360x200    fits
```

Delay's third column was cut off mid-word — `Deca`, `Scatter (continu` — and its first column
ran off the bottom past Feedback, Crossfeed and the mute. Tremolo had been shipping with its
Output knobs clipped since the day it was written, several commits ago. A clipped panel is a
correct layout in a window that is too small, which is why neither arithmetic nor a test
could see it and why both survived review.

The picture is not the test, though. `every_front_end_fits_the_window_it_asks_for` measures
`ui.min_rect()` against the size the front end declares, so this stops being a thing anyone
has to look at. It caught Tremolo the first time it ran. Rendering is what makes a layout
*inspectable*; measuring is what makes it *checked*, and the second is what keeps.

Two smaller things fell out. The Delay panel had a `ScrollArea`, which hides exactly this
class of fault — a plugin window should fit its panel, so it is gone and the test enforces
what it was papering over. And the render showed the second column ending halfway up while
the other two ran to the bottom, so Ducking moved into it: a three-column panel with a column
that stops halfway is wasted width, and only a picture says so.

`delay` names both a front end and one of the Lab's columns, which is `Application` telling
us it is on its way out (ADR-0047 is already superseded). Until it goes, a bare name on the
command line resolves to the front end and `lab:delay` asks for the column, and `render`
prints which file it wrote so the resolution is never silent.

## The front ends had no window, only a panel

Rendering the three front ends answered the question it was built for and then raised a
better one, asked from the pictures: is that the whole UI? It was not. The Lab's
`editor::layout` opens with three things before any control — a `ResizableWindow`, the 2-bit
ground painted inside it, and a ten-point inset — and the front ends had none of them. Each
one's `ui` called `panel` straight on the raw `ui`, so all three shipped as bare sections
flush against the top-left corner on the host's default fill, with no ground, no frame, no
inset and nothing naming which of the four plugins you had open.

This is the same failure as the clipped windows and it went unseen the same way: every one
of those layers is invisible to a test that checks parameters, and nobody can see a missing
background in source. The difference is that this one survived *being rendered* — the
pictures were taken, and it took a person looking at them to ask.

The three layers come out into `editor::chrome`, which the Lab now calls too; its render is
byte-identical afterwards, which is the cheapest possible proof that the extraction moved
nothing. What stays behind in `layout` is the Lab's heading, because there it shares a panel
with the preset picker and the three front ends have no picker to share with. They get
`editor::title` instead, which keeps the one fact that explains why a heading needs a panel
at all: on the bare noise the title was the least readable text in the editor.

Adding chrome moved every window size again, and the fit test re-measured all three:

```
  delay       1120x1140 -> 1120x1190     content 1080x1180
  tremolo      420x390  ->  340x430      content  284x420
  micropitch   360x200  ->  320x240      content  284x232
```

The widths came *down* on the two small ones. Empty space either side of a panel is
invisible on a default fill and obvious on a noise field, so painting the ground is what
showed those windows were too wide, the same way rendering showed the others were too short.

One change to the test rather than the code: it collects every front end that does not fit
and reports them together. The first version stopped at the first failure, which during this
change would have meant three runs to learn three numbers that one run had already computed.

## The suite becomes BitShop, and the windows start computing themselves

Two changes that are one change: the plugins are `BitShop <module>` now — Lab, Delay,
Tremolo, Micropitch — with one `VENDOR_NAME` so a host lists them together, fresh CLAP ids
under `dev.bitshop.*` and fresh VST3 class ids. The old ids are gone rather than kept, which
means a session saved against `dev.reverb-lab.delay` will not find its plugin. That is the
right trade while nothing has shipped, and it is the last moment it is free. The crates, the
repository and the bundle are still `reverb-lab`; only the plugin-facing names moved.

The sizes stopped being written down. They had been corrected twice by hand — once when the
first render showed them clipped, once when `editor::chrome` added the ground and the inset —
and a number that has to be corrected every time the layout moves is a number the layout
should be producing.

The Lab computes its own size from row counts, and the obvious move was to copy that. It does
not transfer, for a reason the Lab's own model states: `choice` draws a wrapped grid of
`selectable_label`, so its height depends on how wide each variant's *text* is. Thirteen note
divisions come to five rows, six topologies to four, four channel modes to four. The Lab
avoided this by turning its selectors into drop-downs — "every multi-row selector is one row
now that the enums are drop-downs" — and that is what makes its arithmetic possible. A
thirteen-item drop-down for note divisions would be a worse control than the grid, so the
front ends keep the grid and give up the arithmetic.

What is left is to measure, which this crate already does everywhere else and which the Lab
itself falls back on for `PANEL_WIDTH` ("measured rather than added up"). A front end's size
is now one layout pass in four thousand points of room, rounded up, cached per process:

```
  delay       1120x1190 -> 1080x1181
  tremolo      340x430  ->  284x421
  micropitch   320x240  ->  284x232
```

Measuring a panel wants the parameters, and the parameters carry the window size, so the
measurement would have asked for the number it was computing. A `MEASURING` flag breaks that
circle: while it is set the editor state takes any size, and the ground is not painted, since
generating a noise field costs real time and cannot move a control.

The fit test had to be replaced rather than kept. It compared a written-down number against
the layout, and there is no written-down number left to be wrong — it had become a tautology.
What survived the change is the question the big measuring room raises: the panel is measured
with room to spare and then the window is cut to what it came to, so does it still lay out
the same way at that tighter size? `every_computed_window_is_a_fixed_point` asks exactly
that, and shrinking the computed width by sixty points makes all three fail.

## The Reverb front end, and a prediction that did not survive contact

The fifth plugin is the Delay from the other end of the axis: same network, same resolve,
same engine, opened dense instead of at the identity. Thirty-seven parameters over seven
groups, with the delay's controls, the tremolo, the feed matrix and the detuner held. The
brief was "focus on late reflections, not full delay controls, low density might just do
it", and low density does do it — walking density down *is* a pattern of discrete early
reflections, which is ADR-0028's claim being spent rather than worked around.

The part worth recording is the part I got wrong. Building the Delay taught that the way to
find a group boundary is to ask the presets, so I asked them first this time, and predicted
that the reverb presets would force `delay_level` out of `EarlyGroup`: five of the seven set
it explicitly, so a panel that could not write it would load them wrong. I wrote that
reasoning into the module header, the group's doc comment and the test's, and then
mutation-checked the test by adding `delay_level` to the hidden-group sweep — and it passed.

`Settings::default` already sets `delay_level: 0.0`, with the comment beside it saying
exactly why: "the delay silent and the network up, so a preset that writes nothing about the
halves still arrives as a reverb rather than as a delay". The presets restate the base
rather than change it. Every claim I had written was false, and the mutation is the only
thing that caught it — the test itself passed either way, which is precisely what a test
that passes for the wrong reason looks like.

So `EarlyMixGroup` stays, because a reverb with no say in how much early reflection it has
is missing a control, but it stays on a design argument rather than on evidence. That is a
thinner reason than `TailGroup`'s and it is now written down as thinner, in the ADR and in
the code. The rule from before is untouched; what is new is that a boundary moved without
being pushed, and the difference between the two cases is worth being able to see.

Two smaller things. `base()` is `default()`, so "base" and "the plugin's starting point" are
one value — worth knowing before reading any preset as a diff. And the five reverb presets
that spell out levels they do not change are not wrong, but they read as though they are
changing something; that is how the wrong prediction got made in the first place.

## Four buttons, a roll-off, and a phase relationship that was already there

Three preset tickets, and only one of them turned out to need a preset.

**#67, the Dimension D**, was the real work: four presets for the SDD-320's four buttons,
built from one constructor because the hardware's buttons select a depth-and-rate pair and
nothing else, so writing the other dozen settings out four times would only invite them to
drift apart. What makes it a Dimension rather than a chorus is one setting —
`mod_stereo_phase_turns` at a half turn, so the sides sweep in opposition and the width comes
from them disagreeing about *when* rather than about how long. The engine already had every
part; what was missing was the pair of numbers four times over.

**#65, the SPX-90 Symphonic**, already had a preset of that name. What the ticket added was
a fact about the hardware: roughly 12 kHz of bandwidth at a 31.25 kHz sample rate, which is
half of why that program is remembered as warm rather than clean. One setting, and the
measurement moved the way it should — the 30-100 Hz figure went from 0.140 to 0.247 as the
top came off. The unit's stereo cross-feed matrix is *not* modelled and the comment says so:
this preset uses no delay half for it to apply to, and the scatter matrix is a different
structure arriving somewhere similar rather than the same one.

**#66, the tri-stereo chorus**, asked whether 120° between the voices was achievable, and the
answer was already in `fdn.rs`:

```rust
self.mod_depth * self.lfo.value_offset(i as f32 / n as f32)
```

Line `i` of `n` is offset by `i/n` turns, so the phase is spread evenly across the lines
whatever the count. At three lines that *is* 0°, 120°, 240° — the thing the ticket asks for,
already built, with nothing to add.

What is in the way is not the DSP. `LineCount` offers 1, 2, 4, 8 and 16 because R11 made line
counts powers of two, and `LineCount::from_count` rounds *down*, so a preset asking for three
lines is applied as two and the 120° becomes 180°. The matrix itself would run: `Mixer::apply`
has a general fallback arm, documented as "unreachable, and slow rather than wrong", and
three lines would make it reachable and put a chorus on the unoptimised path.

So the ticket is a line-count question wearing a preset's clothes, and the existing
`Tri-Stereo` preset answers the *spatial* half a different way — four rings at full
separation, placing voices across the field rather than staggering their phase (R73). Whether
to add a third line count is a change to R11's decision and belongs with it, not here.

## Five of the six backgrounds were not being used, and the sixth has no twin now

The repository was 21 MB of tracked files, 19 of them PNGs in `dsp-plugins/res`. Six
backgrounds, and `git grep` found references to two: `bg-delay`, `bg-mod`, `bg-reverb` and
`bg-trem` had zero hits anywhere in the tree. They are from the attempt where each front end
had artwork of its own, and nothing has loaded them since the front ends started sharing
`editor::chrome`. 12.9 MB, deleted, with the build unaffected because nothing referenced them
to begin with.

The remaining pair was the interesting one. `bg-light.png` and `bg-dark.png` *were* both
loaded — `include_bytes!` in `assets.rs`, chosen between by `Finish::from_visuals` following
the host's own light/dark flag — so the first answer to "do we still use these?" was yes, both.
The better answer was that the light one should not exist, for a reason that had nothing to do
with size: the panels, their hairlines, the shadows and the text are all built for a dark
ground, and `panel` branched on `dark_mode` to serve the other case. A host reporting a light
theme therefore got the light artwork *and* light panels — the one combination that cannot be
read, and one no release ever chose on purpose.

So the finish is gone rather than defaulted. `Finish` with it, and `LIGHT_LEVELS`, and the
`finish` parameter on `background::rgba` and `background::png`, and the branch in `panel`.
`chrome` now pins `dark_mode` before painting, which is the honest version of what the editor
has always assumed.

The check that this changed nothing: regenerating the artwork after the refactor produced a
byte-identical `bg-dark.png` (`11f6371b8460a93e`), and the headless render still passes the
blank-field and distinct-colour tests it passed before.

21 MB of tracked files is now 4.9 MB. That is HEAD, not the clone: the blobs are still in
history, and getting them out of a clone is a rewrite, which is a separate decision.

## The tri-chorus wants a line count that is not a power of two, and cannot have one

The entry above left the 120° question as "a change to R11's decision", which was the right
address and an incomplete reading. Settled here, as a null result, because the obvious
improvement is very obvious and somebody will reach for it again.

**The arithmetic first, because it decides the case on its own.** `fdn.rs` offsets line `i` of
`n` by `i/n` turns. A 120° relationship is `i/n = 1/3`, which needs `3i = n`, which needs
`3 | n`. No power of two is divisible by three. So it is not that the powers of two happen to
miss 120° — 4 gives 0/90/180/270, 8 gives multiples of 45, 16 gives multiples of 22.5 — it is
that no power-of-two line count can ever reach it. This is proved rather than measured, which
is the one kind of claim here that does not need a capture.

**What three lines would cost.** R11 is not a menu restriction; it is load-bearing in two
places. `DensitySpine::lines` *computes* the count by snapping to a power of two, and
`set_max_lines` floors the ceiling to one, so a `LineCount::Three` alone changes nothing and
both would have to give. Worse, `effective_groups(3, 2)` is **1** and `effective_groups(3, 4)`
is **3**, and the plugin offers 1, 2, 4 and 8 rings — so at three lines three of the four ring
settings would silently deliver something else. That is exactly the lying control R11 removed,
and `a_ring_count_is_never_silently_reduced` is the test standing over it. Admitting three
lines means weakening that test to let a feature past it.

So the ticket's request and R11 are incompatible, and R11 is the better of the two. Declined.

**What is worth saying to anyone who wants the sound rather than the number.** 120° is a
property of three-voice hardware, not a requirement of lushness: the musical goal is voices
whose sweeps never align, and four lines give four of them evenly spread at 90° with nothing
to change. `Tri-Stereo` is already close to that, by placement rather than by phase (R73).
The hardware had three voices because three BBD lines was what the budget bought.

## Three names for one product, and a 3470-line file that said the old thing

The BitShop rename stopped at the code's edge and said so: the crates, the repository and the bundle kept their names. What that left was `cargo xtask bundle` writing `reverb-plugin.vst3`, `bundle-variants` writing `reverb-lab-avx2.vst3` from a table of its own, and five panels, one `VENDOR_NAME`, five CLAP ids and five class ids all saying BitShop. Three names for one product, and the only authoritative one was the one in the class ids, because those are sixteen bytes a host uses to find a plugin inside a saved project.

That is the part of this worth keeping. **The product's name is now the most permanent name the project has** — more permanent than the repository's, more permanent than any crate's — because it is frozen in identities that cannot change without orphaning sessions. The usual instinct is the reverse: keep branding out of the code because branding moves. Here it has stopped moving, and the crate name is the thing that is free.

So the two were separated rather than merged. The package is `dsp-plugins`, which finishes what ADR-0054 started and gives the workspace a dependency order whose names each say what the crate is. The bundle is `BitShop`, in `bundler.toml`, which the bundler reads. `cargo xtask bundle dsp-plugins --release` now produces `target/bundled/BitShop.vst3` and `BitShop.clap`, checked by running it.

`bundle-variants` had been spelling the output name to find the files it renames. It reads them back now — the one `.clap`, the one `.vst3`, the one architecture directory, the one library inside it. That is the idiom the architecture lookup already used, for the reason its own comment gave: only the bundler knows what it calls this platform. Extending it removed the duplicated name and, incidentally, the hard-coded `.vst3` on the inner library, which is `.so` on Linux and extensionless on macOS.

**The split is the half that mattered, and the rename is the half that gets noticed.** `lib.rs` was three things at 3470 lines: the host-facing vocabulary, the shared parameter set, and the Lab front end with its host contract and the export macros. The other four front ends were siblings of 330 to 620 lines. A directory listing is what a reader meets before any prose, and that one said "a reverb plugin with four extras beside it" — the reading ADR-0053 had already made false. It is now four tiers and a `front/` folder of five, and `lib.rs` is 177 lines of routing.

Nothing in the other modules changed its imports, which was the design of it: the root re-exports flat, as `dsp-core` does, so the tiers are a reading order and not a tax.

**The verification was the whole point and is worth stating precisely.** 297 tests pass, and the same 297 passed before: the failing-test-name sets were diffed empty, not merely counted. Nothing about the DSP moved, so no measurement was re-run. The identity test is untouched and pins all ten ids, because the thing a rename like this must not touch is the one thing a host will not forgive.

**Two things fell out of reading the files by subject.** `GatePosition` had no doc comment: its prose — where the gate sits, and the two positions being different devices — sat above `Application`, fused to that item's doc block, because `Application` had been inserted between the comment and what it described. Nothing warns about that. And `homepage` in the manifest read `mattjc/reverb-lab` against a remote of `mjcourte/reverb-lab`; it is `Plugin::URL` for all five front ends, which CLAP hands a host as its manual link, so five plugins were advertising a dead link.

**Dead code was looked for and not found.** A crate re-exporting everything flat gets no help from `dead_code`, so the probe was to narrow the public surface to what `xtask` actually imports and let the compiler report what nothing reaches. It reported nothing, on every target. The two `#[allow(dead_code)]` constants in `editor` are the layout model, read only by the test that checks it fits the artwork, and documented as such.

What was found instead is a record ahead of its code. ADR-0053 says the feed matrix, the tremolo feeds, `send` and the signal-path row are deleted. They are not: `RoutingGroup` still carries the four feeds, `params.rs` still calls the group "the feed matrix, which ADR-0053 deletes", and the Lab's editor still draws a Signal path section. Removing registered parameters moves the pinned id list, which is a host-contract change owing a record of its own, so this is noted rather than done. The lesson is narrower than it looks: an ADR written in the past tense about work in progress reads, a week later, exactly like an ADR about work that happened.

## The Tremolo front end grows an oscillator, an amplifier and a second offset (#71, ADR-0059)

The Tremolo panel was six parameters and two sections: the oldest front end in the suite and
the one that had learned least from the ones built after it. Three things came over from the
Modulation work — the whole oscillator rather than three waveforms, a character block with
no feedback for it to be inside, and a scope drawn from the component's own code — and one
thing came up that the Modulation work had not had to answer.

**Three claims were written down before they were measured, and all three moved.**

*The first.* `Tremolo::set_bias` was documented as moving the baseline "without leaving the
excursion", and the test written for it asserted that a biased cycle still reaches both
unity and silence. It does not. The normalisation that keeps the excursion from widening
divides the cycle by its own peak, so the far end comes in by whatever the near end was
overshooting by: biased open the cycle keeps unity and gives up silence, biased shut it does
the reverse. The test is now that asymmetry rather than its opposite, and the corrected
reading is the valuable one — a tremolo biased open that still went fully silent would be
the one with the bug in it.

*The second.* The scope draws a reference line across its box at the average gain, and it
was put there on the belief that Shape, Skew and Bias all move it. A square costs exactly
what a sine does, to six figures, and so does a skew of 0.9. The reason is symmetry rather
than coincidence: every shape on the axis is odd about its zero crossings and the skew warp
is odd about the same two points, so the oscillator averages zero at any shape and any skew,
and the gain law is affine in it. **Bias is the only control in that group that is not an odd
operation, and it is the only one that moves the line.** The test was rewritten as the
exactness claim — the mean is `1 - depth/2`, whatever Shape and Skew are set to — which is a
stronger thing than the guess it replaced.

*The third.* The amplifier was placed in front of the oscillator rather than behind it,
deliberately, so that the loud half of each cycle is driven harder than the quiet half. The
cost of that was written as "a saturator flattens the loud half, so the depth that arrives is
less than the depth that was asked for", and at full depth that is simply false. The trough
is silence; a saturator cannot lift silence off zero; the ratio of peak to trough is
therefore whatever it was. What it does do is lift the middle of the travel, so a cycle short
of full depth arrives shallower — and of the five media only the valve does it by an amount
worth naming.

**A fourth figure needed its question restated rather than its answer corrected.** A bucket
brigade's clock coupling and its register's wobble both live on a delay line, and this chain
has none, so the Analog flavour arrives with two of its four facts missing. Whether what is
left is still a sound of its own was made a test — every pair of media must measure apart —
and the first run had the transistor amplifier within 0.004 of Clean, under the bound. The
flavour had not collapsed. Every stage in a `Character` block is normalised to pass a quiet
signal unchanged, so the test was asking a clipper to prove itself on a signal it had no
reason to clip. **How much any medium does is a fact about the level reaching it**, which is
now three tables in `--bin trem` rather than one, and the front end's claim names a level
because it has to.

### A harmonic tremolo turned out not to be a second effect

The question asked was whether a harmonic tremolo could fit, since it needs a band split and
a band split is a second signal path. The answer is that it is one more offset on the
oscillator that was already there: `lp(x)·g(t) + hp(x)·g(t + band)`, with the split
complementary so the halves reconstruct the input exactly. A band offset of zero is then the
plain tremolo it was *bit for bit* at any crossover, which is what let it be a knob instead
of a mode. ADR-0059 carries the argument, including what exact reconstruction gives up — the
real circuit's filters are not complementary and the phase error between them is part of its
sound.

The panel it lands on has a shape it half had already. **Stereo** is the offset between the
two sides and **Bands** is the offset between the two halves of the spectrum; each is a plain
tremolo at zero and a different named effect at half a turn. Four reads of one oscillator,
and the scope draws one curve per read that actually *differs* — one when the sides are
together and there is one band, four when neither is.

### Two notes on method

**The alignment of a panel is measurable, so it is a test and not a number.** The Shape
section's width is its picture's, and the row of sections above it is four sections of knobs;
nothing makes those agree except choosing the scope's width so they do.
`editor::section`'s own comment is the standing warning against hand-adding a row — "a sum
that was wrong by 92 points the first time and would go wrong again on the next edit" — so
the panel is laid out headlessly, the recorded widths are compared, and the failure message
says which way to move the constant and by how much. It said 209.1875 and was right.

**Two sessions in one checkout is a hazard worth naming.** This work and the reverb tank work
ran against the same working tree, and for a stretch `dsp-plugins` would not compile because
`Settings` had grown two fields that `engine.rs` had not yet been given. Nothing was lost,
because the overlap was one file and additive on both sides, but the useful habit was to
build the crate that was actually being changed — `dsp-core` compiles on its own, and so does
`dsp-measure` — rather than reading someone else's half-finished error as one's own.

## The channel menu answered three questions and two of them were already answered

The four-way Channel Mode predates the pans, the tap grid and the cross-feed pair. By the
time all three existed it was deciding things the panel was also deciding, so the menu was
measured one plugin at a time — same impulse through every mode, largest sample the output
moves:

| Plugin | Mono → Mono vs Mono → Stereo | Dual Mono vs Stereo → Stereo |
| --- | --- | --- |
| Mono Delay | 0.000000; 0.000021 with Jitter full | 0.000000 |
| Multitap | live, pans reach it | 0.000000 |
| Mega | live, pans reach it | 0.000000 |
| Dual Delay | live, nothing else reaches it | live, cross-feed 0 reaches it |

Two surprises in that table. The first is that the Mono Delay's four modes are **two**: its
two sides are one line at one time with no pan and no cross-feed, so the output is already
identical on both sides and the mono-out sum is arithmetic on a pair of equal numbers. The
−93 dB that does appear is Jitter de-correlating the two lines' modulation, which is a
measurement of the jitter rather than of the mode.

The second is that Dual Mono is dead on all three tap delays, and for one reason: none of
them has a cross-feed for it to isolate. The Multitap's was removed in the same pass for
being unreachable, which quietly killed the mode on the Mega too.

So the menu became **Input: Mono or Stereo** and the rest went back to the patch. The part
worth writing down is what that cost. The Dual Delay has no pan and no width, so Mono →
Mono was its only one-move route to a summed wet, and it is gone; that is an argument for
giving the Dual Delay a Width, not for keeping a width control with two values hidden in a
routing menu. And two presets were relying on the mode to force a knob behind the user's
back — `Dual Mono Delay` and `Dual Digital` asked for Dual Mono and let it overrule
whatever cross-feed the patch had. They now state `cross_l: 0.0, cross_r: 0.0` themselves,
which is the same sound and an honest one: before this, loading either preset moved a dial
that the panel then drew greyed out, with the reason in a different box.

### The copy-paste that a range comparison found

The Mono Delay's time stopped at 1.2 seconds against the Dual Delay's 2.0, and its constant
carried a reason: a tap sits at a multiple of the base, so the widest spacing already puts
the last arrival at four times the figure. True of the Multitap and the Mega. The Mono
Delay has no taps. The comment had been carried over with the constant, and the ceiling
with it.

Its allocation had the same inheritance and cost more: `(2 + MAX_SPACING) × MAX_TIME_MS`,
five times the base time for a plugin whose longest read is two, holding about four
megabytes a channel that nothing could address. Both are now the Mono Delay's own figures.
Its CLAP description also still read "one delay line read from four placeable taps".

The lesson is narrow and repeatable: a constant copied with its justification will keep the
justification long after it stops applying, and the justification is what stops anyone
rereading it. Comparing the same constant across four sibling plugins found all three in
one pass.

## Cross-feeding two tap grids stays a delay, and a raw scalar cannot hold it there

The Mega Delay is the Dual Delay with the taps exposed, and the Dual cross-feeds its two
lines, so the question is whether the same move between two tap *grids* is a delay or a
reverb. `--bin megacross` runs two engines at 290 and 410 ms, four taps each sending 0.35
back into their own loop, with each engine's output fed into the other's input a block late
— which is what a plugin holding two separate `StereoDelay`s can actually do.

It stays a delay, decisively. Peak echo density tops out at **0.29** against the 0.9 that
marks the point arrivals stop being countable, so the ADR-0028 worry — that cross-coupled
delay lines are just the reverb written again — does not bite at two lines. What the cross
does buy is real: density goes from 0.03 uncoupled to 0.20–0.29 at a quarter turn, six to
eight times as many arrivals in the same window.

**But a plain 0..1 knob cannot be the control.** Every setting at or above 0.5 diverges,
including at feedback 0.3, and the highest stable cross falls from 0.50 to 0.40 as feedback
goes 0.3 to 0.9. The engines each already spend loop gain on feedback and on four tap sends;
a scalar added on top is element-wise control of a two-line feedback matrix, which is the
thing `fdn/mixer.rs` refuses to expose for exactly this reason (ADR-0001..0004).

The fix the project already owns is a rotation rather than a gain — orthogonal at every
setting, so it cannot add energy. It does not fit here. A rotation has to *replace* each
engine's self-feedback, not add to it, and the two engines' feedback is internal to two
separate objects. Replacing it means the pair becomes one object holding a 2×2 matrix, and
that object is an FDN with two lines. So the choice is a measured ceiling near 0.4 on an
external send, or making the Mega's two engines a two-line network — which is the central
claim of the project arriving from the other direction.

### The window was the bug

The first table said cross 0.75 was stable at every feedback. It was a four-second capture
and the divergence had not yet cleared the threshold. At eight seconds the same settings
are unambiguous runaways. The reading had agreed with what I wanted — that a full-range
knob was fine — which is the condition under which a single capture should be trusted
least.

## A tap's send is a vector, and that is what makes two engines safe to wire together

The Mega Delay is the Dual Delay with its taps exposed, and the Dual cross-feeds its two
lines, so the parity move is to cross-feed the two engines. `--bin megacross` measured the
obvious version — each engine's output into the other's input behind a scalar — and the
news was mixed. It stays a delay: peak echo density 0.29 against the 0.9 that marks
uncountable arrivals, so ADR-0028's worry does not bite at two lines. But everything at or
above 0.5 diverges, at feedback 0.3 as well, and the ceiling falls to 0.40 by feedback 0.9.

That failure has a name in this project. A scalar on top of loops already spending gain on
feedback and four tap sends is element-wise control of a two-line feedback matrix, which is
what `fdn/mixer.rs` will not expose and for this exact reason.

The shape that works came from asking what a tap's Send actually is. It is already a
**share**: the base read is pinned at one, the sends are weighed against it, and the round
trip is the Feedback value however many taps send (ADR-0043). So the cross is not a second
control, it is the same one pointing somewhere else. `Tap::cross` joins `Tap::send` in the
same normalising sum, and what crosses lands on the other delay's *feedback write* rather
than its input, so it goes round at Feedback once rather than twice. The pair is then one
two-line matrix whose column sums are still one.

`--bin taproute` is the sweep that had to survive: feedback 0.3 to 1.5, send 0 to 0.8,
cross 0 to 1, two and four taps. Stable everywhere, above unity included — where the delay
is already self-oscillating by its own design and the cross cannot be blamed for it. No
ceiling needed, where the scalar needed one at 0.4.

**The surprise is that density falls.** 0.033 down to 0.016 at four taps as the cross goes
up. Routing a tap away simplifies its own engine's loop while the pattern crosses over, so
this buys a change in *where each figure lands*, not more arrivals. The version that raised
density was the one that could not be held stable. Worth saying out loud, because the
obvious reason to reach for these knobs is to thicken a tail and they will not do it.

### Two bad measurements on the way

The first `megacross` table called cross 0.75 stable at every feedback. It was a
four-second capture and the divergence had not cleared the threshold yet; at eight seconds
the same settings are unambiguous runaways. The reading agreed with what I wanted — a
full-range knob — which is when a single capture is worth least.

The first `taproute` table said the whole design was unstable. The model multiplied the
crossing gain by the tap count *and* took it off an output that already summed those taps,
so it injected several times the real send and every setting diverged. A measurement that
condemns a design deserves the same suspicion as one that flatters it.

## Found by ear twice, by a test never

`One Way Cross` on the Dual Delay sounded mono from a test bundle. It was: with
`direct = 1 - crossfeed`, the two lines are written

```text
  L = in + f_L (1 - c_l) + f_R c_l
  R = in + f_R (1 - c_r) + f_L c_r
```

and their coefficient vectors agree whenever `c_l + c_r == 1`. The preset sat at 0 and 1,
which is the extreme case of that condition rather than an escape from it, so at one time
and one feedback the two lines held the same samples for ever.

The guard that should have caught it, `every_preset_actually_uses_both_lines`, was written
after `Ping Pong` shipped centred — and it compares the four pairs a preset can differ in.
`One Way Cross` differed in its cross-feeds. It passed. A guard over a plugin's parameters
is a guard over what someone thought the parameters meant.

So the guard now renders: `every_preset_measures_different_on_the_two_sides` plays an
impulse through each preset from a mono source and requires the outputs to differ
somewhere. It failed on exactly one preset, which is the shape a good guard's first run
has. The preset's right line reads at 540 ms against the left's 360 now — with identical
writes, a different read is the only thing that can part two lines.

## The blow-up that was the harness, three times running

Chasing a reported level imbalance on `Split Ensemble`, a bench harness said the Modulation
plugin's BBD character stage grew without bound on broadband input. The figure was 76x. The
harness was corrected and it became 99x. Corrected again — proper block sizes this time,
since the module header says the LFO is evaluated at block edges and ramped across the
block, and the first version had handed `process` the whole two-second buffer as one block —
and it became **170x**. Each correction made the number worse, which should have been the
tell much earlier than it was: a quantity that moves that way under scrutiny is being
measured, not observed.

Nothing was wrong. Run in `dsp-core` directly — `StereoDelay` at feedback zero, BBD
character 0.35, post placement, clock mapping, the preset's own shape and skew — the output
peaks at 0.21 from an input peak of 0.125 and the second half measures 0.99 of the first.
Run through the plugin's own `configure`, the real path: peak 0.15, no growth. The component
and the front end were both clean the whole time.

The harness was rebuilding the signal chain by hand outside `configure`, and a chain
rebuilt by hand is a second implementation of it. That is the same mistake as a scope widget
drawing its own idea of a waveform, which this project already has a rule against — and the
rule had not been read as applying to test harnesses, which is where it bites hardest,
because a wrong picture is at least visible.

The guard that came out of it runs the **real** `configure` over every preset, at three
levels three decades apart and three block sizes, and checks that nothing is still building
after two seconds. Its first run found one thing worth knowing and no bug: `Jet Flange`
reaches six times its input, which is a resonant flanger doing what a resonant flanger does.
It holds that gain rather than building on it, and the figures scale with the input to three
figures across two decades, so the peak bound is loose and the growth bound is tight. That
is the right shape for this guard: what is being guarded against is a runaway, and a
flanger's resonance is not one.

**Measure the thing, not a copy of the thing.** Where a path already exists in the code, the
test calls it.

## The spacebar fix that only ever worked on one platform

Reported from Reaper: the editor swallows the transport's spacebar, and every other
plugin passes it through. The diagnosis at the time was egui's — a clicked widget keeps
focus, `egui_wants_keyboard_input()` answers from whether *any* widget holds focus, so one
click anywhere took the key until the window closed. `release_the_keyboard` surrenders
focus at the end of every frame unless a value is being typed, three tests pin it, and the
report was treated as closed.

It was not closed. Dogfooding found the spacebar still gone, in *all* of the plugins, which
is the shape of a result that says the mechanism was never the one in play.

Reading down from the host: the VST3 `onKeyDown` path is not it — `on_virtual_key_from_host`
in `nice-plug-egui` returns `false` unconditionally with a `// TODO`, so the host keeps the
key. The key that reaches the editor arrives from the OS instead, through baseview's
Windows message hook. That hook grabs any keyboard message addressed to one of its windows,
calls the window procedure, **discards what it returns**, and blanks the message so nothing
downstream sees it:

```rust
let _ = wnd_proc::<BaseviewWindow>(msg.hwnd, msg.message, msg.wParam, msg.lParam);
return true;
```

and in the procedure itself:

```rust
if let Some(event) = opt_event {
    window_bv.handle_event(Event::Keyboard(event));   // the EventStatus goes nowhere
}
```

`egui-baseview` computes that status with care, consults `egui_wants_keyboard_input()` to
build it, and comments that this is what lets DAW shortcuts through. On Windows nobody reads
it. The macOS backend binds it (`let status = Self::trigger_event(...)`), so the fix works
there and has always been dead on Windows. `Frame::set_key_capture(KeyCapture::IgnoreAll)`
is discarded by the same line, so the knob the library offers for exactly this does not
reach either.

Two things worth keeping from this. The first is that **a fix needs to be verified at the
layer that was failing**, not at the layer the explanation named: three tests passed, they
were testing a return value that is correct and unread, and no test of ours could have
caught it because the discard is in a dependency. The second is that a plausible mechanism
that fits the symptom is not the mechanism — egui really does keep focus after a click, and
that really would swallow the spacebar if anything downstream were listening.

What remains is a choice rather than a fix, because the lever is in a dependency: honour
the status in a patched baseview, or stop the window taking Win32 focus so the message is
never addressed to it. Neither is a line of ours to change.

## Sweeping a compressor's release time does nothing, and the control next to it does a lot

The Flutter plugin was asked for as "modulation controls on its release time so we can do
some forced flutter tremolo post compression". The idea is a good one and the reasoning
behind it is sound: a tremolo placed *after* a compressor runs on its own clock and ignores
the music, whereas a sweep placed *inside* the compressor can only move what the compressor
is already moving, so the depth follows the playing. A tremolo the signal has to earn.

The release time was the obvious place to put the oscillator, and it was built there first:
one `Lfo` walking the release coefficient multiplicatively, in octaves rather than
milliseconds so the same gesture means the same thing at a 40 ms release and a 2 s one.

`--bin flutter` then measured it, as the peak-to-peak spread of the output envelope over
the settled part of a run, against the same figure with the depth at zero. The difference
is what the control earns. Across four programs — a steady tone at 220 Hz and at 55 Hz,
bursts with gaps, and plucked notes decaying to nothing — a full-depth sweep across four
octaves of release earned:

```
    steady 220 Hz           +0.05 dB
    steady 55 Hz            -0.09 dB
    bursts 220 Hz           -0.25 dB
    decays 220 Hz           -0.40 dB
```

Nothing, and twice slightly negative. The reason is structural rather than a tuning
problem, which is why no amount of widening the range would have helped: **release governs
how fast gain reduction recovers, not where it is recovering to.** On material that
recovers fully between events — which is most material — changing the release changes the
journey and leaves the destination alone, and the destination is what the ear hears. On
material that never recovers there is nothing for a release time to govern at all.

The same oscillator moved to the *threshold* earns, on the same four programs at a 12 dB
sweep, between +5.48 dB and +8.23 dB. That control moves the target rather than the speed
it is approached at, so it moves the output. It also keeps the whole property the release
sweep was reached for: a threshold means nothing to a signal that never crosses it, so a
level sweep run under the threshold's lowest excursion measures as still (0.00 dB of gain
reduction, and the program's own envelope unchanged), and the flutter grows with the gain
reduction as the level comes up — 2.53 dB at 2.4 dB of reduction, 6.79 dB at 16.

So the design claim survived intact and only its implementation was wrong. Both controls
ship: Sweep is the one that works and Release Flutter is kept beside it, labelled as
measuring almost nothing, because the measurement needs something to point at and because
the obvious thing for the next person to try is exactly this. No preset writes it, and
`no_preset_claims_the_release_sweep_does_something` is what keeps that true.

The method point worth keeping: **the destination of a modulator matters more than its
depth, its rate or its shape**, and none of those three would have revealed the problem.
Four octaves is an enormous sweep. It was inaudible because it was pointed at a rate.

## The same hidden-group bug, twice, wearing different clothes

The Reverb holds four network-shape parameters and the gate in groups the host cannot see.
That cost a silent plugin once already: a wrapper wakes smoothers at `activate` by walking
`param_map()`, a held group is not in `param_map()`, so its smoothers were never woken and
read zero forever. `wake_held_smoothers` fixed it and the module header says why.

Writing user presets, the same fact bit again from the other side, and this time nothing
would have been silent in a way anyone could hear. `apply` set every parameter through the
host — `raw_begin_set_parameter`, `raw_set_parameter_normalized`, `raw_end_set_parameter` —
which is the right thing to do, because it is what gives the host automation and undo. The
wrapper resolves the `ParamPtr` to a host hash through `param_ptr_to_hash`, built from the
exposed map. A held parameter is not in it:

```rust
None => crate::nice_debug_assert_failure!("Unknown parameter: {:?}", param),
```

That is the whole branch. In a debug build it asserts; in release it is a no-op. The value
is never set, no error is returned, and `raw_begin_set_parameter` and `raw_end_set_parameter`
take the identical branch, so all three calls succeed in the sense that none of them does
anything.

What makes this worth writing down is how it would have presented. The preset would load.
Everything drawn on the panel would move. The four network-shape parameters would stay
wherever the *previous* preset left them — which, for a player loading one preset after
another, means a preset that sounds slightly different each time you come back to it, with
no control on screen to explain the difference. It would have been diagnosed as the
network being unstable long before anyone suspected the loader.

It was found by reading the wrapper rather than by a test, and only because the gate had
already taught that held groups are not where you assume they are. The fix is that held
parameters are written straight to the parameter and their smoothers woken by hand, which
is sound precisely because nothing outside the plugin has a handle on them — the same fact
that caused the bug is what makes the fix safe. Two tests now hold it: one that a captured
preset contains the held ids at all, one that applying it moves both the value and the
smoother. Mutating either half of `apply_held` fails them.

The general shape: a group that is deliberately invisible to one system will be invisible
to *every* part of that system, including the parts you have not thought about yet. Twice
now the cost has been a thing that looks like it works.
