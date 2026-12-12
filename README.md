# reverb-lab

A workspace for writing and measuring high-performance reverb algorithms in Rust, with a
VST3/CLAP wrapper for testing in a DAW.

## Layout

| Path | What it is |
| --- | --- |
| `crates/reverb-core` | The DSP. No dependencies, no allocation in `process`. |
| `crates/reverb-measure` | Offline IR capture and decay analysis, plus the `measure` binary. |
| `crates/reverb-plugin` | nice-plug wrapper exporting VST3 and CLAP. |
| `xtask` | `cargo xtask bundle` — builds the plugin bundles. |

### `reverb-core` modules

* `delay` — power-of-two ring buffer. Scalar `tap`/`write` for clarity, `read_block`/
  `write_block` for the fast path (contiguous copies, no per-sample wrap test). Three
  interpolation grades: integer, linear, Catmull-Rom cubic.
* `filter` — one-pole lowpass (in-loop HF damping), `LowShelf` (in-loop bass multiply,
  bit-exact pass-through at unity gain), sample-rate-derived DC blocker, and RBJ biquads
  used both for analysis and for the runtime post high-pass and low-pass.
* `allpass` — Schroeder allpass with an owned delay line. Bypasses itself at zero gain,
  because an allpass with `g = 0` is not a no-op but a pure `z^-M` delay.
* `stereo_delay` — stereo feedback delay with cross-feed, per-channel damping, glided
  time changes and dual-tap modulation, so the feedback path and the output tap can be
  modulated independently.
* `lfo` — sine and triangle, normalised phase in turns, with a phase-offset read so
  several taps can share one oscillator.
* `mixer` — the feedback matrix. Generated as `exp(sK)` for a fixed skew-symmetric
  generator and then orthonormalised, so it is orthogonal at every scatter value and
  sweeping it provably cannot change the decay. Also holds the ping-pong topology. The
  module documents the three constructions that were tried and rejected, with their
  measured failures.
* `fdn` — the feedback delay network. 1–16 lines, prime and pairwise-coprime delay
  lengths, two in-loop allpass diffusers per line, four input diffusers, per-line HF
  damping and bass multiply, continuous per-line pan, and modulated fractional taps.
* `density` — the density spine (was `spine`). One control from 0 to 1 driving line count, scatter,
  line diffusion, input diffusion, pan spread and modulation depth, with staggered knees
  so the three diffusion-like quantities arrive in order. Decay is deliberately not one
  of them.
* `tone` — the decay-colour macro. One control from warm to even driving loop
* `micropitch` — a few cents of detune, opposite on each side. Cheap because the splice
  interval scales with 1/|1 - ratio|, which at nine cents is ten seconds.
* `character` — the lo-fi and nonlinear blocks, plus the flavour-and-amount spine
  over them. Placement inside the feedback loop is the design decision, not a detail.
  damping, bass multiply and its crossover. Holds loop damping above the band
  that makes a tail throb; brightness is the post low-pass's job, not this.
* `regions` — the nine notated landmarks and the perceptual metric over them. Converts a
  coordinate to a name, or to a description of where it sits between two names. Its third
  axis is *effective* brightness, the lower of in-loop damping and the post low-pass:
  reading in-loop damping alone left Hall and Cathedral unreachable, since ADR-0006 holds
  the loop above 7 kHz. See ADR-0024.
* `denormal` — FTZ/DAZ scope guard. Measured at 1.5x on the 16-line network and 5.4x on
  a 4-line one; the ratio shrinks as the baseline work grows, but the cost it removes is
  the same.
* `util` — decay-time to feedback-gain, Jot's mode-density bound, prime helpers,
  Hadamard, dB conversion.

## Decisions

`docs/adr/` holds one record per architectural decision — what was chosen, what was
rejected, and the evidence. It exists because `reverb-core`'s design rules cap what a
comment may carry to what the code cannot say, and that only works if the trimmed
reasoning has somewhere to go. Several records hold measurements whose code is gone and
which therefore cannot be regenerated: the three rejected scatter constructions in
ADR-0003 are the clearest case.

## Measuring

```
cargo run --release -p reverb-measure -- --t60 2.0 --damping 6000
```

Captures the impulse response, runs Schroeder backward integration, and fits T60 per
octave band against the requested value. Writes `out/ir.wav` and `out/edc.csv`.

**The bands are the measurement; broadband is not a decay time.** A damped tail is a sum
of bands decaying at different rates, so its curve bends and a single fitted exponential
depends on how much spectrum there is to integrate — which makes it a function of the
sample rate. It stays printed below the table, with that caveat, because it is still valid
for comparing two settings at one rate. See
[ADR-0023](docs/adr/0023-quote-decay-per-band.md).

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

## Plugin

```
cargo xtask bundle reverb-plugin --release
```

Produces `target/bundled/reverb-plugin.vst3` (a bundle directory) and
`reverb-plugin.clap`, built for `x86-64-v3` — AVX2 and FMA — which is the default in
`.cargo/config.toml` so that anything built here can be handed to someone else.

### Builds for other machines

```
cargo xtask bundle-variants
```

Produces one bundle per instruction set, named for what it needs:
`reverb-lab-avx2` at `x86-64-v3` and `reverb-lab-avx512` at `x86-64-v4`.

**Install one, not both.** They share a VST3 class id and a CLAP id deliberately, so a
project saved with either opens with the other — which also means a host shown both lists
one plugin twice.

The flags are explicit levels rather than `target-cpu=native`. Native ties a binary to
whoever built it, and a bundle built here on an AVX-512 host crashed a Comet Lake machine
with an illegal instruction in half a minute: `vcvtusi2ss`, EVEX-encoded, one of 69 in a
binary that also used a `zmm` register 3397 times. ADR-0025. To audit any build:

```
objdump -d target/bundled/reverb-lab-avx2.vst3/Contents/x86_64-win/reverb-lab-avx2.vst3 \
  | grep -c zmm
```

To install, copy the bundle to either of:

* VST3: `C:\Program Files\Common Files\VST3\`
* CLAP: `C:\Program Files\Common Files\CLAP\`

Or point REAPER at `target/bundled` directly under Options → Preferences → Plug-ins →
VST → Edit path list, which avoids a copy on every rebuild.

### The editor

The plugin ships a GUI built with `nice_plug_egui`, so REAPER shows a real editor
rather than its generic parameter list. Three columns, laid out by signal flow:

* **Early Reflections (Delay)** — range, times, offsets, link, feedback, cross-feed,
  damping, level,
  send to late; with the shared **Modulation** section beneath it.
* **Late Reflections (Reverb)** — density, decay, size, pre-delay, damping, bass multiply and
  crossover, level; with **Structure** (line count, topology, input focus) beneath.
* **Tone (post)** and **Output**.

Density and Decay sit side by side deliberately. Density drives six internal
settings at once as it walks the density spine; Decay is not one of them, so moving
along that spine does not change how long the tail lasts, and having them adjacent makes
that independence visible.

Every control is a `ParamSlider`, which reports gesture begin/end to the host, so
automation recording and host-side parameter learn work with no extra plumbing.
The window is resizable and its size is saved with the parameters. All 31
parameters are present; there is a mechanically checked 1:1 mapping
between the `Params` struct and the controls.

Enum controls with a few options — Range, Shape, Mix Topology, Channel Mode — are
segmented buttons rather than sliders, so the choices are visible without dragging through
them. `nice_plug_egui` ships only `ParamSlider`, so these are ordinary egui selectable
labels driven through `ParamSetter` with the begin/set/end gesture calls the host needs to
record the change; `Enum::variants` supplies the names, so the helper works for any enum
parameter without naming its variants. Lines (Max) has five options and stays a slider,
where its numeric ordering is the point.

`ParamSlider` already supports **double-click or Ctrl+click to reset** a control to its
default, **Shift+drag** for fine adjustment, and clicking the value to type one. Alt+click
is not a reset — in nice-plug's source that binding is commented out, having been intended
for text entry. The editor states these gestures in its Notes column, since nothing else
advertises them.

Not in this MVP: a region map with a position marker, and per-line pan and time
editing. Both need a canvas rather than a list, and are tracked in
[BACKLOG.md](BACKLOG.md).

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
needs two disjoint sub-networks, which is the Rings topology (R2) in
[BACKLOG.md](BACKLOG.md).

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
  instead of `Option<Box<dyn Editor>>`, so there is a `type Editor = EguiEditor<ReverbLabApp>`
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

The strongest case is quantisation, which is what GOALS argued from the start: an output
quantiser adds a fixed-size error to a shrinking signal, so its noise is constant, while
quantising *inside* the loop writes each pass's error into the delay where it is read
back, re-quantised and added to the next one. Measured, at 8 bits and 0.8 feedback:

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
and even at 1, built as `reverb_core::tone::Tone` in the same shape as the density spine.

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
cargo run --release -p reverb-measure --bin ringing
cargo run --release -p reverb-measure --bin throb
cargo run --release -p reverb-measure --bin matrixmod
cargo run --release -p reverb-measure --bin character
cargo run --release -p reverb-measure --bin cents
cargo run --release -p reverb-measure --bin groupdelay
cargo run --release -p reverb-measure --bin ridge
cargo run --release -p reverb-measure --bin ringpan
cargo run --release -p reverb-measure --bin lofi
cargo run --release -p reverb-measure --bin diffusers
cargo run --release -p reverb-measure --bin gate
cargo run --release -p reverb-measure --bin matvec
```

### Presets

The parameter space is continuous and mostly unnamed, which is the design but makes it
hard to explore. Thirteen named starting points sit along the top of the editor:

* **Delay** — Slapback, Ping Pong Delay, Dual Mono Delay, Tape Echo, Circulating Delay
* **Modulation** — Chorus, Flange
* **Reverb** — Ambience, Room, Chamber, Plate, Hall, Cathedral

The reverb presets sit on the coordinates of the measured landmarks in `regions`, so
"Hall" here and Hall there are the same place, with each region's `suggested_t60` as the
decay. Delay times are written in milliseconds and converted through the active range, so
they mean what they say.

Every preset carries a value for *every* parameter rather than a sparse set of overrides.
A sparse preset would leave the rest wherever the last one put them, so Plate would sound
different depending on what you tried before it. In the source each one starts from
`Preset::base()` and overrides what it needs, so the literals stay short while the result
stays complete. A test round-trips every value through its parameter's own normalisation,
because an out-of-range preset value does not fail loudly — it clamps, and then the preset
sounds like something nobody chose.

### Signal flow

```
             ┌──────────────┐
  in ───┬───►│ stereo delay │──┬──► x Delay Level ──┐
        │    │ fb/cross/damp│  │                    │
        │    └──────────────┘  │                    ├─► wet ─┐
        │                      x Send               │        │
        │                      │                    │        v
        ├──────────────────────┴─► predelay ─► FDN ─┘      Mix ──► x Output ──► out
        │                                      x Late Level        ^
        └───────────────────────────────────── dry ────────────────┘
```

Useful corners of the parameter space:

* **Late Level 0** — a pure stereo delay with the full delay control set live.
* **Delay Level 0, Send 1** — reverb fed through the delay: rhythmic pre-delay whose
  repeats feed the tail.
* **Delay Level 0, Send 0** — plain reverb; the delay costs CPU and nothing else.

### Parameters

| Group | Parameter | Range |
| --- | --- | --- |
| I/O | Channel Mode | Mono→Mono / Mono→Stereo / Stereo→Stereo / Dual Mono |
| Output | Micropitch | 0–50 cents (opposite on each side) |
| Output | Micropitch Mix | 0–100 % |
| Output | Mix | 0–100 % |
| Output | Output | -36 to +12 dB |
| Tone | Post High-pass | 20 Hz – 1 kHz, 12 dB/oct (bypassed at 20 Hz) |
| Tone | Post Low-pass | 1–20 kHz, 12 dB/oct (bypassed at 20 kHz) |
| Delay | Delay Range | Flange 0.1–20 ms / Chorus 5–60 ms / Short 20–400 ms / Long 0.1–2 s |
| Delay | Delay Time L / R | 0–100 % of the selected range, log-mapped, displayed in ms |
| Delay | Delay Offset L / R | 0–100 % of that channel's delay time (fake ping-pong) |
| Delay | Delay Link L/R | bool |
| Delay | Tempo Sync | bool |
| Delay | Delay Div L / R | 1/32 … 1/1, dotted and triplet |
| Delay | Delay Feedback | 0-150 % (past 99 only while an in-loop saturator bounds it) |
| Delay | Delay Feedback R | 0–99 % (when Feedback Link is off) |
| Delay | Feedback Link R to L | bool, default on |
| Delay | Delay Input | 0–100 % (both sides → one side, for ping-pong) |
| Delay | Delay Cross-feed | 0–100 % (100 % sends all feedback across) |
| Delay | Delay Damping | 200 Hz – 20 kHz |
| Delay | **Character** | 0–100 % (one axis of degradation, per flavour) |
| Delay | Character Flavour | Analog (BBD) / Tape / Digital |
| Delay | Char In Loop | bool (in the loop it accumulates; after it, it does not) |
| Delay | Delay Level | 0–100 % |
| Delay | Delay → Reverb Send | 0–100 % |
| Mod | Mod Depth | 0–100 % of the range's own maximum (5/15/30/60 ms) |
| Mod | Mod Rate | 0.01–30 Hz |
| Mod | Reverb Mod Depth | 0–3 ms |
| Mod | Reverb Mod Rate | 0.05–5 Hz |
| Mod | Matrix Mod Depth | 0–100 % (movement without pitch movement) |
| Mod | Matrix Mod Rate | 0.01–4 Hz |
| Mod | Mod Shape | Sine / Triangle |
| Mod | Mod Stereo Phase | 0–180° |
| Late | Pre-delay | 0–500 ms |
| Late | **Density** | 0–100 % (the density spine: delay to cloud) |
| Late | Lines (Max) | 1, 2, 4, 6, 8, 10, 12, 14, 16 (CPU ceiling) |
| Late | Mix Topology | Scatter / 1, 2, 4 or 8 Rings |
| Late | Ring Separation | 0–100 % (each ring onto its own pan position) |
| Late | Ring Amount | 0–100 % (identity to full ring, continuous) |
| Late | Width | 0–100 % pan spread (no longer tied to density) |
| Late | Input Focus | 0–100 % (every line, to a single line) |
| Late | Decay (T60) | 0.05–20 s |
| Late | Size | 0.25–2.0 |
| Late | Freeze | bool (infinite hold, lossless) |
| Late | **Tone** | 0–100 % (warm to even: decay colour, one axis) |
| Late | Late Level | 0–100 % |

Gain-like parameters are smoothed per sample. Structural ones (delay times, decay, size,
cutoffs) are applied once per block, which is inaudible for them and keeps `powf` and
`exp` out of the inner loop. Delay-time changes additionally glide inside `StereoDelay`
over ~50 ms, because stepping an interpolated read pointer clicks.

## Licensing

`reverb-core` and `reverb-measure` are MIT OR Apache-2.0. `reverb-plugin` is GPL-3.0:
nice-plug itself is ISC, as nih-plug was, but its VST3 export path links Steinberg's GPL-licensed VST3
interfaces. The CLAP build carries no such restriction.

### Chorus and flange

The delay path is a short modulated delay summed with dry, which is exactly a
flanger. Two things make that usable rather than nominal:

* **Cubic interpolation** on the modulated tap. Linear interpolation's
  fractional-delay filter is `(1-f) + f*z^-1`, whose gain at Nyquist is `1-2f` —
  unity at `f = 0`, a complete null at `f = 0.5`. Sweeping the fraction sweeps the
  high end in and out, giving a level pump locked to the LFO. The 4-point
  Catmull-Rom kernel loses 0.8 % at 6 kHz against linear's 7.6 %; there is a test
  asserting the RMS error is at least 3x better.
* **Ramped LFO.** The oscillator is evaluated at block edges and linearly
  interpolated across the block. Holding it per block steps the read pointer by a
  fraction of a sample every block, which is an audible stair in a flanger sweep.

Starting points: **Flange** range, time ~20 %, depth 60 %, rate 0.3 Hz, triangle,
feedback 50–80 %, Late Level 0. For chorus, the **Chorus** range, depth 30 %,
rate 0.8 Hz, sine, stereo phase 90°, feedback 0.

## The Density control

`Density` is the one knob that matters. It walks the whole range from a clean single
repeat to a diffuse cloud, driving line count, scatter, both diffusion stages, pan
spread and modulation depth along a staged curve. `Lines (Max)` is a CPU ceiling
rather than a second sound control: the density spine still makes the full journey, it just
does so within the budget.

Measure what it actually does:

```powershell
cargo run --release -p reverb-measure -- --density-sweep --t60 2.0
```

That prints echo density, mixing time and T60 at eleven points along the axis. The
measured table and the three bugs it caught are in [GOALS.md](GOALS.md).

Explore the mixing-matrix topologies, including which ring routings are continuously
reachable and which can only be modes:

```powershell
cargo run --release -p reverb-measure --bin topology
```

Map the named regions and check that each name is earned:

```powershell
cargo run --release -p reverb-measure -- --regions
```

Nine landmarks — Slapback, Plex, Bloom, Ambience, Room, Chamber, Plate, Hall, Cathedral —
defined as volumes rather than presets, so a sound can be inside one, inside two, or
described as between them.

**Decay is deliberately not part of a region.** A plate at 1 s and a plate at 4 s are both
plates, so `Coord` has no decay axis and moving to a landmark never overwrites a decay you
have set. Every region is measured at the same decay, and all nine are still distinct:
Plate mixes in 72 ms and Hall in 412 ms, a factor of 5.7, which is the measured reason that
choosing between them from a decay knob never worked.

Three stretch goals are written up there too: a micropitch doubler (most likely to
be built — small detunes splice 96x less often than a full harmonizer, so the hard
part of pitch shifting mostly goes away), a real editor, and reaching a spring
reverb sound (least likely, and the section explains why).

Scatter, the two diffusion amounts, pan spread and modulation depth are no longer
exposed individually, because the density spine drives them. They are the obvious
candidates to re-expose as bipolar trims once there is an editor to put them in.

## The circular delay

Ping-pong is a ring: energy walks line 1 -> 2 -> ... -> N -> 1. On its own that is
not enough to get a rotating multi-tap delay, because the input used to enter every
line at once, so all N line delays sounded together and the circulating pattern was
buried among them. **Input Focus** fixes that by controlling where the signal enters.

Measured on 4 lines at 23.0 / 40.6 / 71.9 / 127.1 ms, diffusion off:

```
  Input Focus 0 (uniform)        Input Focus 1 (one line)
    23.0 ms   0.480  <- ring       23.0 ms   0.966  <- ring
    40.6 ms   0.578                63.6 ms   1.000  <- ring
    63.6 ms   0.496  <- ring      135.5 ms   0.593  <- ring
    71.9 ms   0.416               262.6 ms   0.683  <- ring
   112.5 ms   0.343               285.6 ms   0.354  <- lap 2
   127.1 ms   0.624               326.2 ms   0.367  <- lap 2
   135.5 ms   0.294  <- ring      398.1 ms   0.218  <- lap 2
```

At full focus only the cumulative sums survive — 23.0, 63.6, 135.5, 262.6 ms, each
at its own pan position — and the whole pattern repeats once per 262.6 ms lap. The
bare line delays measure 0.000, 0.001 and 0.000, so nothing is leaking.

The control is continuous rather than a mode, and it is safe to sweep for the same
reason per-line pan is: the input vector is applied once per sample on the way in,
never inside the feedback loop, so it cannot move the decay time or threaten
stability. A test asserts the decay rate holds across the sweep, and the gains are
bit-exact 1.0 at zero. Injected energy is held constant, so the control changes
where the signal enters and not how loud the result is.

Density does not drive it: where the signal enters is a routing choice, not a point
on the delay-to-cloud journey. See it for yourself with:

```powershell
cargo run --release -p reverb-measure --bin topology
```

## Where this is going

**[BACKLOG.md](BACKLOG.md)** is the list of outstanding work, ordered so nothing comes
before what blocks it and otherwise smallest scope first. It holds only what is not built
yet: completed work is left to the code, `git log` and the decision records.

**[docs/adr/](docs/adr/README.md)** holds why each decision went the way it did — one
record per decision, with the alternatives that were rejected and the evidence that ruled
them out. Several carry measurements whose code is gone and which therefore cannot be
regenerated.

[GOALS.md](GOALS.md) is the original design document. Most of it has been superseded by
the records above and it is slated for retirement under R35; the continuum analysis and
the modulation source-bank design still live only there.
