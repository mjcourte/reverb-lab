# Goals

> Note: written while the density spine was simply `Spine`. "The spine" in this
> document means the density one unless it says otherwise; the code now calls it
> `DensitySpine`, alongside `CharacterSpine`.

What this project is trying to be, and the design questions that are still open.

## Design stance

1. **Parameter space over preset lists.** Named sounds ("hall", "plate", "tape") are
   *regions* in a continuous space, not separate algorithms. Where a named sound genuinely
   requires a different operator rather than different coefficients, say so explicitly
   rather than pretending a knob covers it.
2. **Measure, don't assert.** Every claim about decay, density or cost gets a number from
   `reverb-measure`. "Sounds about right" is not a decay time.
3. **One structure where one structure will do.** Delay, multi-tap and reverb are the same
   machine at different settings (see below). Duplicated signal paths are a last resort.

---

## The delay–reverb continuum

> *"Does delay always remain on as a component of reverb lines? Where is the breakpoint,
> or is there a plex/multidelay region between delay and reverb?"*

Yes, always — and yes, there is a middle region.

A reverb **is** a set of delay lines. There is no delay-free reverb; an FDN is literally
N delay lines plus a mixing matrix. So the question is not whether delay is present but
what separates the perceptual categories.

### The discriminator is density, not time

The intuitive answer — "reverb is a delay with lots of feedback" — is wrong, and it is
worth being precise about why. A single delay line with feedback already has an
exponential decay envelope and a well-defined T60. Decay time does not distinguish the
two. What distinguishes them is **how many reflections arrive per second** and **how many
resonant modes exist per Hz**. Those are two views of the same quantity.

* **Echo density.** Below roughly 30–50 ms of separation the ear fuses successive arrivals
  into one event (the precedence effect); above it, you hear a discrete echo. For a tail
  to read as *diffuse* rather than as a pattern of echoes, echo density has to climb to
  the order of a thousand arrivals per second. A single line at 250 ms produces 4 per
  second. That is five orders of magnitude, and it is the whole gap.
* **Mode density.** Jot's criterion, already implemented in `util::min_total_delay_secs`:
  total delay across the network must be at least `0.15 * T60` or the tail sounds like
  discrete ringing modes. This is the frequency-domain statement of the same requirement.

### Three regimes

| Regime | Lines | Delay lengths | Cross-coupling | Diffusion | What you hear |
| --- | --- | --- | --- | --- | --- |
| **Comb / coloration** | 1–2 | < ~25 ms | none | none | Timbre change, not an echo |
| **Discrete delay** | 1–2 | > ~50 ms | none or ping-pong | none | Countable repeats |
| **Multi-tap / "plex"** | 3–8 | ~20–150 ms | weak | light | A cluster, a texture; early reflections |
| **Reverb** | 8–16+ | spread, coprime | full-rank unitary | heavy | A continuous wash |

The "plex" region is real and is where early reflections live. In the literature it is
usually called a multi-tap delay or an early-reflection generator. It is not a blend of
delay and reverb; it is its own useful place, and it is the part most reverbs get wrong.

### The architectural consequence

An FDN with its **mixing matrix set to the identity** is exactly N independent delay
lines — a parallel multi-tap delay. The same FDN with a **full Hadamard matrix** is a
reverb. Nothing else about the structure changes.

So the continuum is not a crossfade between two effects. It is one parameter of one
structure: how much the delay lines are allowed to talk to each other.

A tunable orthogonal matrix makes this a knob. Build the Hadamard out of butterflies
whose angle is a parameter:

```
        [  cos θ   sin θ ]
  B(θ) = [ -sin θ   cos θ ]
```

`B(θ)` is orthonormal for every θ, so the loop stays lossless at any setting and all
decay continues to come from the explicit per-line gain. At **θ = 0** it is the identity:
N independent delays, zero scattering. At **θ = 45°** it is the Hadamard butterfly: full
scattering. Cascade `log2(N)` stages of these and one angle sweeps the whole range.

This gives a single **Scatter** (or **Coupling**) control that walks continuously from
pure multi-tap delay to full reverb, with no mode switch, no crossfade, and no stability
risk anywhere along the way. Everything else — decay, size, damping, diffusion — keeps
working the same at every point on that axis.

Open question for the design: whether the *input diffusers* should be on the same axis or
stay independent. Allpass diffusion is what smears a transient; scattering is what spreads
energy between lines. They are separable, and keeping them separate may be more useful
than tying them together.

---

## A. Delay character models: digital / analog / tape

Target: these are **regions in one parameter space**, consistent with the stance above —
but honestly, not entirely. Breaking it down:

### What is genuinely a point in parameter space

| Character | Mechanism | Parameterised as |
| --- | --- | --- |
| Digital | clean, flat, exact | all character params at zero |
| Analog (BBD) | limited bandwidth, compander noise, soft clipping | feedback-path lowpass cutoff, saturation drive, noise floor, per-repeat HF loss |
| Tape | wow & flutter, head bump, saturation, gap loss | delay modulation (wow < 6 Hz, flutter 6–30 Hz), low-shelf resonance ~50–100 Hz, saturation drive, lowpass |

All of the above are continuous and can share one block: **saturation → filter → noise →
modulated delay**. "Analog" and "Tape" become named points, exactly as wanted.

### What is NOT a point in parameter space

Two things are structural, and pretending otherwise would produce a model that does not
behave like the thing it imitates:

1. **BBD clock coupling.** In a real bucket-brigade device the delay time *is* the clock
   rate, so a shorter delay has a higher sample rate and therefore more bandwidth. Delay
   time and brightness are mechanically linked. That is a *parameter dependency*
   (`cutoff = f(delay_time)`), not a coordinate. It has to be a routing that is on or off.
2. **Tape hysteresis.** Magnetic hysteresis is a nonlinearity with memory — the output
   depends on the magnetisation history, not just the present sample. A static saturation
   curve, however shaped, cannot produce it. This is a different operator, present or
   absent.

A third, milder one: on tape, playback speed variation *is* the delay modulation, so
pitch and time wobble are inherently coupled. That one is fine, because it is the same
mechanism a digital modulated delay already has.

**Proposed resolution:** one continuous character space plus two structural toggles
(`bbd_clock_coupling`, `tape_hysteresis`). Named characters are presets over all of it.
This keeps the stance and stays honest about where it breaks.

### Early digital: bit reduction

A third character class, distinct in mechanism from both analog and tape:

| | Analog (BBD) | Tape | Early digital |
| --- | --- | --- | --- |
| Mechanism | saturation + bandwidth limit | saturation + wow/flutter | quantisation + decimation |
| Artefact | soft clipping, compander noise | pitch wobble, head bump | quantisation noise, aliasing |
| Maths | multiplicative, smooth | multiplicative + time-varying | **additive, discontinuous** |

This matters because it is the first character that is *additive* rather than
multiplicative. Saturation scales a signal; quantisation adds an error floor. So it does
not interact with the decay calibration the way saturation does.

Mostly continuous and therefore spine-friendly:

* **Bit depth** — 4 to 24 bits, with a continuous mapping so it can be swept.
* **Sample-rate ratio** — the early units ran at 31.25 kHz or lower, which both darkens
  and aliases.

The one structural piece: true decimation needs a sample-and-hold, not just a filter, so
that the aliasing is genuine rather than imitated. Small addition, but it is an operator
rather than a coefficient.

**The placement question is the interesting one.** Quantising *inside* the feedback path
means every pass re-quantises, so the error floor accumulates as the tail decays and the
quiet end of the tail becomes progressively grainier. That is precisely the sound of an
early digital rack reverb, and it only happens if the quantiser is in the loop. A single
quantiser on the output cannot produce it.

### Spring: the clearest thing that cannot be a toggle

Spring reverb is worth stating explicitly as a case that does *not* fit the continuum,
and the reason is instructive rather than a limitation of our design.

A helical spring carries **dispersive** waves: group velocity depends strongly on
frequency, with a characteristic transition around 3–4 kHz. An impulse therefore arrives
as a chirp — the familiar "boing" — rather than as an impulse. Real tanks add to this:

* Several propagation modes (longitudinal and torsional), each with its own dispersion
  curve, coupled at the transducers.
* Two or three springs in parallel, deliberately of different lengths and gauges so their
  resonances do not coincide.
* Nonlinear clank at high drive.
* **Low** mode density, which is why it sounds wiry and metallic — the opposite of the
  lushness the spine drives toward.

Why it cannot be a parameter setting in what we have: **every delay line in this design
has constant group delay.** A delay plus a damping filter delays all frequencies equally.
Dispersion is a different operator, and no choice of coefficients in our structure
produces it. The parameter that matters most for a spring — dispersion steepness — has no
coordinate in our space at all.

Digital spring reverbs disappoint for exactly this reason. Most approximate the chirp with
a short allpass cascade, which gets its direction right but not its steepness, and misses
the multi-mode interference entirely. Doing it properly needs a dispersive delay line: on
the order of a hundred graded allpass sections per spring, which is what the published
models (Välimäki and others) use.

**But it is not a separate algorithm either.** The building block is the one we already
have — the per-line allpass. The difference is quantity and grading:

* A reverb line is one delay plus 1–4 allpasses, all at the same coefficient.
* A spring is approximately *one* line with a long cascade of allpasses whose
  coefficients are *graded* to shape a target dispersion curve.

So spring becomes reachable if `diffusers_per_line` becomes a parameter with a high
ceiling and the allpass coefficients get a profile rather than a single value. That is a
real extension, but it reuses the existing machinery rather than bolting on a second
engine — and it would sit at a far corner of the space (few lines, huge diffuser count,
graded coefficients, low scatter) rather than on the spine. The nonlinear clank stays a
separate structural toggle, like tape hysteresis.

## B. Delay stereo modes

* Mono (one line, summed)
* Dual mono / dual delay (independent L and R, no interaction)
* Mono → dual (one source feeding two times; the basis for ping-pong with cross-feed)
* Mono → stereo, ratio-linked (R time = L time × ratio; ratio as a free value and as
  musical ratios such as 2:3, 3:4)

Partly present already: `StereoDelay` has independent times and cross-feed, and the
plugin has a link toggle. Needs the routing enum and the ratio link.
Note that ping-pong is *mono → dual plus cross-feed*, not a mode of its own.

## C. Tempo sync

* Free time in ms, or synced to host tempo
* Divisions: whole through 1/32, each with straight / dotted / triplet
* Per-channel division when in dual mode
* Host tempo via nice-plug's `ProcessContext::transport()`; must degrade gracefully when
  the host reports no tempo

## D. Reverb as parameter space, with notation

No "hall / plate / room" algorithm switch. Instead:

* The parameters stay primitive and physical (decay, size, scatter, diffusion, damping,
  modulation, density).
* Named sounds are **annotated regions**: a named point plus a basin in normalised
  parameter space.
* A readout says where you are: "Plate 80 %", or "between Room and Hall". This makes the
  space legible without turning it back into a preset list — and it is a genuinely nice
  feature, not just documentation.
* Regions get defined by measurement, not by ear alone: a "plate" region should be
  characterisable by its measured echo density, mode density and T60-vs-frequency slope.

## E. Unified structure

One FDN whose scatter angle spans multi-tap to reverb (see above), fed by the stereo
delay, so the whole plugin is a single signal path with no mode switches. The current
`Delay Level` / `Late Level` split becomes less of a routing trick and more of a genuine
position in the space.

## F. Performance

* Block-processed, SIMD-widened FDN using the transpose-to-lanes pattern, diffed
  sample-for-sample against the scalar reference.
* 8- and 16-line networks so long decays satisfy the mode-density bound.
* Benchmarks beyond the current denormal comparison.

## G. Measurement

* Echo-density estimate over time (needed to define the regions in D objectively).
* T60 vs frequency as a curve, not a seven-row table.
* Automated check that the SIMD path matches the reference bit-for-bit, or within a
  stated tolerance.

---

---

## Control architecture

A per-line control scheme runs into a parameter-count wall very fast, and the way out
depends on a structural distinction that is easy to miss.

### Three matrices, not one

An FDN has three separate pieces of routing, and they are **not** equally dangerous:

| | What it is | Applied | Safe to expose? |
| --- | --- | --- | --- |
| **b** (input vector) | how the source feeds each line | once | **Yes** |
| **A** (feedback matrix) | how lines feed each other | **every pass** | **No** |
| **c** (output vector) | how each line reaches the outputs | once | **Yes** |

`b` and `c` are applied a single time, so any values at all are stable — they can only
change level and imaging. `A` is applied on every pass, so the signal is multiplied by
`A^k` after k passes; its eigenvalues are raised to the k-th power, and anything above
unity diverges while anything below it adds uncontrolled decay.

**Per-line pan lives in `c`.** It is therefore completely safe: panning a line cannot
change its decay, the network's stability, or anything else about the dynamics. It is a
readout, not part of the loop. Pan can be freely continuous, per line, with no
constraints whatsoever.

The per-line feedback row — "line 1 into every other line" — is `A`, and that is the one
place where unconstrained control costs you the losslessness guarantee.

### Pan

Continuous `-1.0..=1.0` per line, constant-power law:

```
    theta = (pan + 1) * PI / 4
    c_left[i]  = cos(theta)
    c_right[i] = sin(theta)
```

Consequences worth knowing:

* This **replaces** the current trick of taking two orthogonal Hadamard rows as the L/R
  output taps. That trick guaranteed decorrelated outputs; explicit pans let you choose,
  including choosing badly. All pans centred gives a mono tail — correct behaviour, not
  a bug.
* The useful default is a spread pattern (alternating or fanned), which recovers the
  decorrelation the orthogonal rows gave for free.
* Constant power (-3 dB at centre) is right for a reverb tail because the lines are
  largely incoherent. At the low-scatter end of the continuum the lines are *more*
  correlated, so the law is slightly wrong there and a centred pan will bump. Probably
  not worth interpolating the pan law against scatter, but that is the reason if it is
  ever audible.

### The parameter-count problem

For 16 lines, exposing everything per line:

| Group | Count |
| --- | --- |
| Feedback matrix `A` | 256 |
| Pan | 16 |
| Time / division | 16 |
| Character (drive, tone, noise) | 48 |
| Modulation (2 sources x depth + phase) | 64 |
| **Total** | **~400** |

VST3 can carry 400 parameters. A host's generic UI cannot present them usefully, and
more to the point nobody can tune 400 values by ear. So the rule is:

> **Expose the generators, not the elements.** `O(N)` parameters that *produce* the
> per-line values, with per-line override as an escape hatch rather than the interface.

Concretely, per-line values come from distributions the user shapes:

* **Pan** — `spread` (0..1) plus `pattern` (alternating / fan / mirrored / seeded
  random). Generates 16 pans from 2 controls.
* **Time** — `size` plus `skew` over the coprime-prime table. Generates 16 lengths from
  2 controls.
* **Character** — global settings plus a `jitter` amount, so lines differ without being
  individually dialled.
* **Feedback `A`** — `scatter` angle plus `topology`, never element-wise. See below.

That lands the macro layer at roughly 35–40 host parameters including the delay section,
which a generic UI handles comfortably.

### If a full matrix editor is ever wanted

A custom GUI could let someone draw an arbitrary `A` and still stay lossless, by
**projecting it onto the nearest orthogonal matrix**: take the polar decomposition
`A = UP` and keep `U`. The user's intent is preserved in the sense that `U` is the
closest orthogonal matrix to what they drew (in Frobenius norm), and the loop is
guaranteed stable regardless of what they draw. This is the right way to offer raw matrix
control, and it belongs behind a real editor, never on host sliders.

### Modulation: a small source bank, not per-line oscillators

Sixteen independent LFOs is the obvious design and the wrong one.

What decorrelation actually needs is independent **phase**, not independent **rate** —
which is why [`Lfo::value_offset`] already exists and why `StereoDelay` uses one
oscillator read at two phases. Independent rates matter only when the goal is genuinely
incoherent wobble, as on tape, and that is better described as a *spectrum* of
modulation (slow drift, wow, flutter) than as sixteen arbitrary rates.

So:

* **2–3 master sources**, e.g. drift (<0.5 Hz), wow (0.5–6 Hz), flutter (6–30 Hz).
* **Per-line phase offset** for each source, generated from a spread control.
* **A small routing matrix**: source x target depth, where targets are `time`, `pan`,
  and `filter cutoff`.

That is 3 rates plus ~9 routing depths plus one spread control, against 16 oscillators,
and it gives *control over the character* of the modulation rather than sixteen knobs
that all do the same thing.

Note that modulating **pan** is a genuinely good effect — energy visibly moving across
the field as the tail develops — and it is safe, because pan is in `c`. Keep it sub-audio
or the amplitude modulation generates sidebands.

### The spine: one axis, many parameters

The thing that makes this tractable is that the journey from a clean delay to a lush
cloud is **not** a walk through a high-dimensional space. It is a *path* — a 1-D curve
through that space — and the per-line values are functions of position along it.

Getting from delay to cloud requires moving roughly seven things at once:

| Underlying quantity | Delay end | Cloud end |
| --- | --- | --- |
| Scatter angle | 0 deg (independent lines) | 45 deg (full mixing) |
| Time distribution | tight, musical, few | wide, coprime primes, all 16 |
| Allpass diffusion per line | none | heavy, nested |
| Pan spread | narrow or discrete | wide |
| Modulation depth | 0 | 1–2 samples |
| HF damping tilt | flat | tilted |
| Input diffusion | none | 4 cascaded allpasses |

In practice these are *correlated* — nobody wants wide pan spread with zero scatter, or
heavy diffusion on a clean slapback. So they do not need seven controls. They need one
control that traverses a well-chosen path, plus a few that let you step off it.

```
    density: 0 ............................................. 1
    |            |                  |                       |
    clean        multi-tap          early-reflection        reverb
    delay        / "plex"           cloud                   tail
```

Each underlying quantity is a smooth function of `density` with its own knee, so the
whole thing stays continuous — no segment boundaries, no mode switches. Scatter opens
early, diffusion ramps in the middle, modulation appears late.

**Per-line values are never stored as 16 numbers.** Each is a closed-form function of
line index, driven by two parameters at most:

```
    time[i]  = base * ratio^(i / N), snapped to the nearest coprime prime   // 2 params
    pan[i]   = spread * pattern(i)                                          // 2 params
    phase[i] = i / N                                                        // 0 params
    gain[i]  = feedback_gain(time[i], t60, fs)                              // derived
```

So the per-line layer costs about six parameters in total, not `6 * N`.

### What the control surface actually is

This section used to carry its own estimate of the control count. It drifted, as a second
copy of a fact always does, so the authoritative version now lives in one place:
**"The control surface: public, internal, derived"** below, which is checked against the
code. The shape of the claim has held up — one spine, deviations around it, per-line detail
generated rather than typed — but the figure is 31 plugin parameters rather than the ~20
guessed here, and the growth was all tone and delay controls, not structure.

### The catch, stated plainly

A macro that moves seven things is only as good as the path it follows. If the path is
badly chosen, *every* position along it sounds mediocre, the user is forced into per-line
editing anyway, and the macro is worse than useless because it also hid the real
controls.

So tuning the spine is not a convenience feature bolted on at the end — **it is the main
artistic work of the project**, and it has to be done with measurement alongside ears:
echo density, mode density and the T60-vs-frequency curve sampled at intervals along
`density`, checking that the progression is monotonic and that nothing collapses in the
middle. This is what `reverb-measure` is for, and it is why the echo-density estimator in
goal G is a prerequisite rather than a nice-to-have.

This also unifies the spine with the region notation in goal D: the spine is the backbone
of the notated space, named regions are positions along it, and the deviation controls
are the distance off it.

### What makes it lush, specifically

Worth naming, because "turn up density" means nothing without knowing what density buys:

* **Echo density** — scatter plus diffusion. The dominant term.
* **Nested allpass diffusion inside each line.** This is the one most easily missed. A
  bare 16-line FDN sounds grainy and slightly metallic; a Dattorro plate sounds lush with
  only four lines, and the difference is the allpasses. Per-line diffusion buys more
  perceived lushness per CPU cycle than anything else available, which is also why it is
  the answer to "will 16 lines be enough".
* **Slight modulation** — 1–2 samples is enough to stop modes ringing.
* **Decorrelated stereo** — pan spread, or orthogonal output rows.
* **No audible early structure** — input diffusion and pre-delay.

### Where we deliberately leave the continuum

Modes are allowed, but each one needs a reason that is structural rather than
convenience. The full list, with its justification:

1. **Topology: identity / rotation / permutation.** The single-cycle ring used for
   ping-pong has determinant `(-1)^(N-1)`, so for even N it sits in a different connected
   component of `O(N)` than the identity and no continuous energy-preserving path reaches
   it. It generalises to N lines as energy walking 1 -> 2 -> ... -> N -> 1, which combined
   with per-line pan is energy physically travelling across the stereo field.

   **This was originally stated as "true ping-pong is necessarily a mode", which is too
   strong.** The obstruction applies to that particular permutation, not to ring routings
   in general — see "Beyond ping-pong" below. Only the n = 2 stereo case is genuinely
   stuck.
2. **BBD clock coupling.** `cutoff = f(delay_time)` is a parameter dependency, not a
   coordinate in parameter space.
3. **Tape hysteresis.** A nonlinearity with memory is a different operator, not a
   coefficient setting.
4. **Tempo sync and divisions.** "Dotted eighth" is not continuously interpolatable with
   "triplet quarter". Discrete by nature.

And explicitly **not** modes, because they reduce to continuous controls:

* Mono / dual-mono / mono-to-dual / ratio-linked stereo — all of these are just pan
  configurations plus an input-routing blend. The earlier "stereo modes" list collapses
  into `pan` plus `input width`.
* Hall / plate / room — regions in parameter space, as already decided.
* Delay vs reverb — the scatter axis.

### A warning about character inside the loop

Saturation is a contraction: it reduces the gain of large signals. Putting it inside a
feedback loop therefore makes **T60 level-dependent**, and the `util::feedback_gain`
calibration stops predicting the measured decay. That is exactly what tape does and is
usually desirable, but it means:

* The measured-vs-requested T60 check in `reverb-measure` will start showing error once
  character is engaged, and that error is the model working, not a regression.
* Decay time should be measured at several input levels once character exists, because
  there is no longer a single answer.

This is a further argument for the decision already taken — character in the delay lines
rather than inside the FDN's 16 feedback paths.

### Sketch, as built

The original sketch here described a `Mixer` holding a butterfly angle and a
`Topology::{Identity, Rotation, Permutation}`, and a `Line` carrying a character block and
per-source modulation arrays. None of that survived contact with the measurements. What
exists:

```rust
/// Per-line state. MAX_LINES of these, always allocated.
struct Line {
    delay: DelayLine,
    base_time: f32,                            // prime, at size 1.0
    time: f32,                                 // after size
    loop_length: f32,                          // time + active diffuser delays
    gain: f32,                                 // derived from loop_length and T60
    damp: OnePoleLp,                           // HF damping
    lf: LowShelf,                              // bass multiply
    diffusers: [Allpass; DIFFUSERS_PER_LINE],  // inside the loop
    base_diffuser: [f32; DIFFUSERS_PER_LINE],
    pan: f32,                                  // -1..=1, feeds the output vector
    pan_gain_l: f32,
    pan_gain_r: f32,
}

/// The feedback matrix, generated rather than stored element-wise.
struct Mixer {
    n: usize,
    scatter: f32,          // 0..1, mapped to a rotation angle via exp(sK)
    topology: Topology,    // Scatter | PingPong
    a: Matrix,             // the generated matrix
    generator: Matrix,     // the fixed skew-symmetric K
}
```

Three differences worth noting, because each was forced by a measurement rather than
chosen: the diffusers are per-line and inside the loop (density compounds per pass);
`loop_length` exists separately from `time` (the allpasses lengthen the loop, and the decay
gain must be computed from the whole of it); and the character block is absent because it
has not been built yet.

## Open decisions

Answered so far, with the reasoning kept for when it needs revisiting.

These need answers before the next build-out:

1. **Scatter axis** — **decided, but not as proposed.** This item originally suggested a
   tunable-butterfly matrix. That was tried and abandoned: a single sweep of pair
   rotations cannot reach a uniform orthogonal matrix however the angles are chosen, and
   at 8 lines the strongest path carried 57x the weakest. What shipped instead is a
   geodesic, `exp(sK)` for a fixed skew-symmetric generator, followed by Gram-Schmidt.
   Orthogonal at every setting, so sweeping it provably does not change decay — measured
   late energy 0.0022 / 0.0024 / 0.0025 across the full range. See
   [`mixer.rs`](crates/reverb-core/src/mixer.rs), which records the three rejected
   constructions with their numbers.

2. **Line count** — **decided: 16 lines.** On whether more would be needed: 8 is the
   usual minimum for a convincing tail, 16 is where most commercial FDN reverbs sit, and
   past 16 the returns fall off faster than the cost. Memory is not the constraint (16
   lines of 100 ms at 48 kHz is ~300 KB); the constraints are that more lines make the
   delay-length distribution harder to tune, and that very long decays need *longer*
   lines rather than *more* of them to satisfy the mode-density bound. If 16 lines still
   sound thin, the fix is nested allpass diffusion *inside* each line (as a Dattorro
   plate does) rather than 32 lines — per-line diffusion buys more density per CPU cycle
   than line count does.
3. **Character block placement** — **decided: best quality, in the delay lines.** The
   saturation / filter / noise / hysteresis block goes in the delay path, not inside the
   FDN's feedback lines. Revisit if it proves insufficient. This keeps a nonlinearity out
   of a 16-path feedback loop, which is both the CPU-expensive and the
   stability-questionable place to put one.
4. **Structural toggles** — **decided: accepted.** `bbd_clock_coupling` and
   `tape_hysteresis` exist as switches on the delay lines. Whether they are per-line or
   global is still to be explored: per-line allows asymmetric L/R character (which is
   what real dual-head tape machines do) at the cost of twice the state and a harder
   stability argument when they sit inside a cross-fed loop.
5. **Region notation** — **decided: core.** Normalised parameter coordinates and the
   named-region lookup live in `reverb-core`, so the measurement harness can define and
   verify regions without a plugin or UI in the loop.

---

## The density spine, as measured

`Density` is a single control that walks from a clean delay to a diffuse cloud by driving
six structural settings along a tuned curve: line count, scatter, per-line diffusion,
input diffusion, pan spread and modulation depth. See
[`density.rs`](crates/reverb-core/src/spine.rs) for the curves and why the knees are staged
rather than parallel.

Measured with `cargo run --release -p reverb-measure -- --density-sweep --t60 2.0`, where
NED is normalised echo density (1.0 = statistically indistinguishable from noise):

```
  dens  lines  scat  ldiff  idiff   pan     30-100ms 100-300ms  300-800ms   mix    T60
  0.00      1  0.00  0.000  0.000  0.30      0.004     0.021      0.032      -   1.70
  0.10      4  0.13  0.000  0.000  0.30      0.021     0.085      0.149      -   1.73
  0.20      6  0.31  0.000  0.000  0.40      0.030     0.282      0.553      -   1.79
  0.30      8  0.47  0.100  0.000  0.50      0.070     0.388      0.870      -   1.74
  0.40     10  0.61  0.187  0.054  0.60      0.081     0.422      0.905    462ms   1.75
  0.50     10  0.75  0.269  0.162  0.70      0.151     0.523      0.945    422ms   1.71
  0.60     12  0.87  0.348  0.269  0.80      0.326     0.609      0.975    288ms   1.68
  0.70     12  1.00  0.426  0.377  0.90      0.550     0.753      1.013    278ms   1.71
  0.80     14  1.00  0.502  0.485  1.00      0.765     0.901      1.007    238ms   1.68
  0.90     14  1.00  0.576  0.592  1.00      0.771     0.939      0.998    118ms   1.72
  1.00     16  1.00  0.650  0.700  1.00      0.766     0.963      1.024    172ms   1.72
```

Three things this is checking:

1. **Mid-tail density rises monotonically**, 0.021 to 0.963, with no reversal. A macro
   control that goes backwards anywhere is worse than no macro at all.
2. **T60 is unaffected**, staying within 1.68–1.79 s of a 2.0 s request across the whole
   sweep. That is the property the design depends on: the mixing matrix is orthogonal at
   every scatter setting, and pan is applied outside the feedback loop, so no position on
   the spine changes the decay.
3. **Mixing time falls** from never-reached to 172 ms, which is the perceptual version of
   the same story.

The early window stays low until roughly density 0.5. That is deliberate rather than a
defect: sparse early reflections are what make the low end of the range read as discrete
taps instead of a short reverb.

### Two bugs this measurement caught

Both were invisible to the ear and to the existing tests, which is the argument for
building the estimator before tuning the curve.

**Echo density is scale-invariant.** It compares a window's samples against that same
window's standard deviation, so a window containing nothing but the DC blocker's −66 dB
settling tail still reports a density — the shape of the artifact. A single delay line
measured 0.955, "fully diffuse", at 300 ms. Fixed with a validity floor referenced to the
impulse response peak, and by averaging over a range rather than sampling one window.

**Settings were being silently discarded by `prepare`.** `capture_ir` calls `prepare`,
which reconstructs the input diffusers — and `Fdn` had no field to restore input diffusion
from, so it snapped back to its construction value of 0.7 every time. Every `idiff`
reading in the first sweep was wrong: the column said 0.000 while the real value was 0.7,
which made the clean end of the spine measure as diffuse. This would have hit the plugin
too, on any host that calls `initialize` after restoring parameters. There is now a test
asserting every setting survives a second `prepare`.

A third, found by the spine's own stability test: **an allpass with `g = 0` is not a
no-op, it is a pure delay.** Zero diffusion still charged every line its full diffuser
delay, so the clean end of the spine arrived about 110 ms late. Diffuser delays now scale
with the diffusion amount, and a zero-gain allpass is bypassed outright.

## Beyond ping-pong: the rest of O(n)

Ping-pong was added as a mode because a cyclic permutation of an even number of lines has
determinant −1 and therefore cannot be reached from the identity by any continuous
energy-preserving path. That is true, but it turns out to be a much narrower statement than
the way it was first written here, and the correction opens up a real axis.

A shift-by-`k` permutation on `n` lines has `gcd(k, n)` disjoint cycles and determinant
`(-1)^(n - gcd(k, n))`. Computed and checked against Gaussian elimination by
`cargo run --release -p reverb-measure --bin topology`:

```
  n = 16
    k   cycles  cycle len   det   reach in n passes   continuous?
    1      1        16       -1          16           NO — mode only
    2      2         8       +1           8           yes
    3      1        16       -1          16           NO — mode only
    4      4         4       +1           4           yes
    8      8         2       +1           2           yes
   15      1        16       -1          16           NO — mode only
```

**Half of them are continuously reachable.** The formula and the measured determinants
agree exactly at every `n` tested. So the obstruction is not "rings are modes" — it is
specifically that a *single* cycle over an even number of lines has the wrong sign.

### Built: input focus, which is what the ring actually needed

The ring routing turned out to be only half of a circulating delay. The input entered
every line at once, so each line's own delay sounded as a tap and the circulating pattern
was buried among them — measured on 4 lines, taps landed at 23.0, 40.6, 63.6, 71.9, 112.5,
127.1 and 135.5 ms, the direct taps interleaved with the cumulative ones.

`set_input_focus` makes the input vector a control: 0 spreads the signal over every line,
1 injects it into one. At full focus only the cumulative sums survive — 23.0, 63.6, 135.5
and 262.6 ms, then a second lap at 285.6, 326.2 and 398.1 — with the bare line delays
measuring 0.000, 0.001 and 0.000. The pattern repeats once per lap and rotates around the
stereo field through the per-line pans.

This is the third control to come out of the three-matrices observation, after per-line
pan and the scatter axis, and it is free for the same reason pan is: **b** is applied once
on the way in, never as `b^k`, so no setting of it can reach the decay time or stability.
The density macro deliberately leaves it alone, because where the signal enters is a
routing choice rather than a position on the spine.

### Built: rings, and a prediction that was wrong

`Topology::Rings { groups }` partitions the lines into that many disjoint cycles.
`Rings { groups: 1 }` is bit-identical to the old ping-pong, and there is a test asserting
so. The group count must divide the line count for the rings to be equal, so a request
that does not is taken down to the nearest divisor rather than refused: 3 groups over 16
lines gives 2. Energy containment is exact — a test injects into one ring and checks every
line of every other ring stays below 1e-6 for three full laps, at seven different
line/group combinations.

**The prediction recorded for this item was that more rings would mean fewer distinct
paths, hence lower echo density and slower mixing. It is false.** Sixteen lines at equal
decay:

```
  groups  lines/ring   NED 30-100ms  100-300ms  300-800ms    mixing    T60    L/R corr
       1          16         0.827      0.939      0.995     230ms   1.77  +0.355
       2           8         0.822      0.939      0.992     235ms   1.74  +0.479
       4           4         0.831      0.954      0.994     250ms   1.78  +0.517
       8           2         0.829      0.960      1.008     185ms   1.81  +0.596
      16           1         0.819      0.944      0.989     240ms   1.83  +0.421
```

Density is flat to within noise at every group count. Sixteen groups of one line — every
line feeding only itself, sixteen parallel combs with no inter-line mixing whatsoever —
measures the same density as one fully-mixed ring of sixteen.

The reason is worth having: **echo density is made by the per-line allpasses, not by the
mixer.** Each line smears its own signal independently, and sixteen lines with two
diffusers each produce a dense tail whether or not they exchange energy. This section of
GOALS already claimed as much — "a Dattorro plate sounds lush with only four lines, and
the difference is the allpasses" — and the measurement is now direct evidence for it. It
is the same lesson as the ringing investigation: the measure in hand was not measuring the
thing being changed.

What the group count *does* change is the stereo image, in the opposite direction from the
obvious guess. One ring of sixteen gives the **widest** image (correlation 0.355) because
each path walks through all sixteen pan positions in turn, so a single echo sweeps the
field. Eight rings of two give the **narrowest** (0.596) because each path only ever
oscillates between two fixed pans, so the imaging is static. So rings are a spatial
control, not a density one, and the useful end is fewer of them.

**For Dual Mono this is necessary but not yet sufficient.** Two rings are genuinely
independent, which is the structural requirement. But per-line pan still alternates by
line index, so each ring spans both sides of the field, and the input still reaches both
rings. Making Dual Mono real needs the pan assignment to follow the group — ring 0 to the
left, ring 1 to the right — and the input routed per group. That is the remaining step and
it is tracked in the backlog.

### Three things worth exploring, in order of promise

**1. Matrix modulation instead of delay modulation.** The most interesting of the three
and the most direct generalisation of what is already built. `exp(sK)` is orthogonal for
*every* `s`, so `s` can be modulated and the network stays exactly lossless. Delay
modulation works by resampling, which is why it causes pitch movement and why its depth
has to be kept to a fraction of a millisecond. Modulating the mixing matrix resamples
nothing — it rotates the state vector — so it should break up stationary modes with **no
pitch artefact at all**. If that works it is a better route to a smooth tail than
chorusing the delays, and it reuses the mixer unchanged.

**2. Cycle structure as a second structural axis.** `gcd(k, n)` is the number of
independent sub-networks, and the reach column proves they really are independent: shift
by 2 on 16 lines reaches only 8 of them, ever. Four rings of four is *four independent
small reverbs sharing one input*, each with its own delays and pan positions — which is a
structurally different sound from one mixed 16-line space, and it is exactly the
multi-room or plex territory this project started out asking about. Scatter controls how
*uniformly* energy spreads; cycle count controls how many places it can spread *to*. The
two are orthogonal.

This is cheap to try: a `Topology::Rings { groups }` branch in `Mixer::rebuild`, since the
mixer already applies an arbitrary matrix. Then measure echo density and mixing time for
1x16, 2x8, 4x4 and 8x2 at equal density and see whether cluster count is perceptually
useful or just arithmetically different. The prediction is that more clusters means lower
echo density and slower mixing at the same line count, because there are fewer distinct
paths — and that prediction is falsifiable with tools that already exist.

**3. Signed permutations — built, see below.** Negating the wrap entry of the
single-cycle ring gives determinant +1 for **even** `n`. The claim as first written
here said "at every `n`", which was wrong, and the numerical check that seemed to
confirm it had only been run at n = 2, 4, 8 and 16. An n-cycle has determinant
`(-1)^(n-1)`, so it is already +1 for odd `n` and the sign flip would spoil it. The
real rule is a pair of cases — plain cycle for odd lengths, signed cycle for even
ones — and exactly one of the two is a rotation at any `n`. There is now a test
asserting it across odd and even lengths alike.

Either way the conclusion stands: a ping-pong that inverts polarity once per lap
*is* a continuous position rather than a mode. What it costs sonically depends sharply on
line count: at `n = 2` the signed version is a 90-degree rotation, L -> R and R -> −L, and
the polarity alternation every two hops is audible as a different comb on sustained
material. At `n = 16` it is one inversion per sixteen hops, which should be close to
inaudible — meaning **continuously reachable ping-pong is nearly free at high line
counts**, and only the stereo case is genuinely stuck in the other component.

### Two further ideas, noted without enthusiasm

**Hierarchical mixing** — mix within groups, then between groups, with the number of
stages as the control. This spreads energy with a different *geometry* from the uniform
geodesic: sub-clusters form before the whole network mixes. Probably audible, probably
subtle, and it overlaps with cycle structure.

**Rings with per-hop gain below unity.** Directional energy flow that fades as it
circulates, a rotating reverb. Attractive sound, but it abandons orthogonality and
therefore the decay guarantee that the entire density spine rests on. It would need its
own calibration, and that cost should be paid only if the sound justifies it.

## Sample rates

The host owns the sample rate and every coefficient is derived from it, so 44.1, 48, 88.2,
96, 176.4 and 192 kHz all behave the same. Verified by measurement rather than by
inspection:

```
  44100 Hz  total 1342.8 ms  250Hz 2.025 s   1kHz 1.963 s   broadband 1.743 s
  48000 Hz  total 1342.4 ms  250Hz 2.114 s   1kHz 1.947 s   broadband 1.730 s
  88200 Hz  total 1342.7 ms  250Hz 2.043 s   1kHz 1.935 s   broadband 1.638 s
  96000 Hz  total 1342.9 ms  250Hz 2.053 s   1kHz 1.919 s   broadband 1.668 s
 176400 Hz  total 1342.4 ms  250Hz 2.101 s   1kHz 1.969 s   broadband 1.551 s
 192000 Hz  total 1342.5 ms  250Hz 2.037 s   1kHz 1.953 s   broadband 1.524 s
```

Total network delay holds at **1342.4–1342.9 ms**, a spread of 0.04 %, and the calibrated
bands land on a 2.0 s request at every rate. Delay lengths are chosen in milliseconds and
then snapped to primes, so the sample counts differ by rate while the *times* do not —
there is a test asserting each line's length in milliseconds agrees within 1 % across all
six rates.

**Broadband T60 does drift**, from 1.74 s at 44.1 kHz to 1.52 s at 192 kHz, and that is
not a calibration error. The broadband figure integrates the whole spectrum, and at
192 kHz there is content up to 96 kHz which the 6 kHz damping filter attenuates hard. More
bandwidth means more fast-decaying high-frequency energy inside the same statistic. It is
a bandwidth-dependent measure, which is the same reason it should not be used to judge
calibration at a single rate either.

### Two sample-rate bugs this audit found

Both were silent: nothing crashed and nothing sounded obviously wrong at 48 kHz.

**Reverb modulation depth was specified in samples.** `set_modulation` took
`depth_samples`, and the spine's maximum was 1.8 — a sample count. A sample is a different
amount of time at every rate, so the reverb modulated half as deep at 96 kHz as at 48 kHz
and a quarter as deep at 192 kHz. The audible consequence is a tail that is less smooth on
a session opened at a higher rate, with nothing in the UI to explain it. The delay side had
always used milliseconds correctly. Now both do, and a test asserts the depth in samples
scales with the rate.

**The DC blocker had a hardcoded coefficient.** `r = 0.9995` is not a frequency: it put the
corner at 3.82 Hz at 48 kHz but 0.95 Hz at 192 kHz. Musically minor, since both are well
below hearing, but it is the same class of mistake as the modulation depth and it was
cheap to fix. The corner is now specified in hertz and the coefficient derived from the
rate.

The general lesson, worth stating because it caught two things here: **a coefficient is
not a setting.** Anything stored as a filter coefficient, a sample count or a delay in
samples is implicitly tied to one sample rate. Store the frequency or the time, derive the
coefficient in `prepare`.

## The control surface: public, internal, derived

"Public" means two different things here and conflating them is how a design ends up with
four hundred knobs. One axis is Rust visibility (`pub`); the other is whether a human is
meant to touch it. They are not the same, and most of the interesting controls in this
design are `pub` in `reverb-core` while being firmly internal to the instrument.

Three tiers:

| Tier | Who writes it | Where it lives |
| --- | --- | --- |
| **1. Public** | the user, via host automation | plugin parameters |
| **2. Internal** | the `Density` macro | `pub` in `reverb-core`, absent from the plugin |
| **3. Derived** | computed from the other two | private fields, no setter at all |

`reverb-core` exposes **11** structural setters on `Fdn`. The `Density` macro writes
**6** of them. The remaining **5** are never touched by it, and that is the mechanism
behind the decay-independence rule rather than a convention anyone has to remember.

### Tier 2: what the Density macro writes

Every one of these is a legitimate control if you are driving the core API from Rust, and
none of them is a plugin parameter. `DensitySpine::apply_to` is the complete list — there is no
other path by which the macro reaches the network:

| Internal control | Driven by | Curve |
| --- | --- | --- |
| `set_lines` | density | `1 + (max-1) * d^0.6`, snapped to 1 or an even count |
| `set_scatter` | density | `ramp(d, 0.05, 0.70)^0.8` — opens first |
| `set_diffusion` | density | `0.65 * ramp(d, 0.20, 1.0)^0.9` |
| `set_input_diffusion` | density | `0.70 * ramp(d, 0.35, 1.0)` — arrives last of the three |
| `set_pan_spread` | density | `0.3 + 0.7 * ramp(d, 0.10, 0.80)` |
| `set_modulation` | density | depth `1.8 * ramp(d, 0.55, 1.0)`, rate fixed at 0.7 Hz |

### Tier 2's complement: the five the macro never touches

`set_t60`, `set_damping_hz`, `set_size`, `set_topology` and `set_line_pan`. These are the
deviations and the mode — the things that remain the user's after the macro has run, which
is why `Region::apply_to` can move you to Plate without disturbing a decay you have
already chosen.

**One hazard, stated plainly.** `set_line_pan` is in that list by name but not in effect:
`set_pan_spread` regenerates every line's pan, so a per-line override is silently lost if
the macro runs afterwards. The ordering rule is *macro first, overrides second*. This is
documented on `set_pan_spread` itself, and it is the single place where the two tiers
collide. If per-line pan ever becomes a plugin parameter it will need a real override flag
rather than a documented ordering.

### Tier 3: derived, and deliberately unreachable

These have no setter in any API, because they are computed and setting them directly would
let the network fall out of calibration:

| Derived | Computed from |
| --- | --- |
| `base_time`, `time` per line | line count and size, snapped to distinct primes |
| `base_diffuser` per line | the line's prime, at fractions 1/3 and 1/7 |
| `loop_length` per line | `time + sum(active diffuser delays)` |
| `gain` per line | `loop_length`, T60 and sample rate |
| `pan_gain_l`, `pan_gain_r` | pan, by the constant-power law |
| the mixing matrix entries | scatter and line count, via `exp(sK)` |

`loop_length` and `gain` are the pair that matter. Decay calibration is a *derived*
consequence of the loop including its allpasses, and the two bugs this project has hit
there — a zero-gain allpass still charging its delay, and `prepare` discarding input
diffusion — were both cases of derived state getting out of step with the inputs it was
computed from. Keeping them unreachable is what makes the single `recompute_gains` path
trustworthy.

### Status: 29 exposed today

| Group | Control | Range | Status |
| --- | --- | --- | --- |
| Output | Mix | 0–100 % | present |
| Output | Output Gain | −36 to +12 dB | present |
| Output | Delay Level | 0–100 % | present |
| Output | Late Level | 0–100 % | present |
| Tone (post) | Post High-pass | 20 Hz – 1 kHz, 12 dB/oct | present |
| Tone (post) | Post Low-pass | 1–20 kHz, 12 dB/oct | present |
| DensitySpine | **Density** | 0–100 % | present |
| Reverb | Decay (T60) | 0.05–20 s | present |
| Reverb | Size | 0.25–2.0 | present |
| Reverb | HF Damping | 200 Hz – 20 kHz | present |
| Reverb | Bass Multiply | 0.25–4.0x | present |
| Reverb | Bass Crossover | 40 Hz – 2 kHz | present |
| Reverb | Pre-delay | 0–500 ms | present |
| Reverb | Lines (Max) | 1–16 | present (CPU budget) |
| Reverb | Mix Topology | Scatter / Ping-pong | present (a mode) |
| Delay | Range | Flange / Chorus / Short / Long | present (a mode) |
| Delay | Time L, Time R | per range | present |
| Delay | Offset L, Offset R | % of time | present |
| Delay | Link | on/off | present |
| Delay | Feedback | 0–99.5 % | present |
| Delay | Crossfeed | 0–100 % | present |
| Delay | Damping | 200 Hz – 20 kHz | present |
| Delay | Send to reverb | 0–100 % | present |
| Modulation | Depth, Rate, Shape, Stereo Phase | — | present (delay only) |
| **Sync** | **Sync on/off, Division L, Division R** | — | **planned** |
| **Character** | **Drive, Bit Depth, SR Reduction, Model, Placement** | — | **planned** |
| **Utility** | **Freeze** | on/off | **candidate** |

### Post tone and bass multiply, now built

Three controls were missing and are now present. The distinction between them is the whole
point, and using one where another is wanted is a common way to make a reverb sound wrong:

* **In-loop damping** makes decay *frequency-dependent* — high frequencies die sooner,
  which is what air and soft surfaces do. It changes T60 per band.
* **Bass multiply** is also in-loop, and is the only control that can make a band ring
  *longer* than the calibrated target. A damping low-pass can only ever shorten.
* **The post high-pass and low-pass** change level per band and leave every decay time
  alone. They sit outside every feedback loop, so they cannot affect stability or
  calibration, and they are applied to the wet path only — filtering the dry as well would
  make them an EQ on the whole track rather than a reverb tone control.

Both post filters are second-order Butterworth, 12 dB per octave, measured at −3.01 dB at
the corner. A one-pole at 6 dB per octave is too gentle to fix low-end build-up, which is
the commonest problem with reverb in a mix and previously had no control at all. At their
extreme settings they are bypassed outright rather than run at near-unity, so "off" costs
nothing and colours nothing — the same lesson as the zero-gain allpass.

**Bass multiply, measured.** The implementation is a first-order low shelf inside each
line's feedback path, supplying gain `g^(1/m - 1)` on top of the calibrated per-pass gain
`g`. Decay goes as `-1/ln(g)`, so a band whose per-pass gain becomes `g^(1/m)` decays `m`
times slower. Stability comes free: the low-frequency loop gain is `g^(1/m)`, below unity
for any positive `m` whenever `g` is. At `m = 1` the exponent is zero, the shelf is
bit-exact pass-through, and the default signal path is untouched.

Per-band T60 for a 2.0 s request, 400 Hz crossover:

| Multiplier | 125 Hz | 250 Hz | 500 Hz | 1 kHz |
| --- | --- | --- | --- | --- |
| 0.25x | 0.71 s | 0.96 s | 1.35 s | 1.60 s |
| 1.0x | 1.99 s | 2.11 s | 2.07 s | 1.95 s |
| 2.0x | 3.65 s | 3.28 s | 2.64 s | 2.17 s |
| 4.0x | 6.29 s | 5.08 s | 3.37 s | 2.35 s |

The 1.0x row is the check that matters: 125 Hz reads 1.99 s, unchanged from before the
feature existed, confirming the pass-through is real.

At 2.0x the 125 Hz band reaches 1.82x rather than a full 2.0x, because a first-order shelf
has not reached its full gain one and a half octaves below its crossover. That is correct
behaviour rather than an error — raise the crossover to get the full multiplier higher up.
The gradient is smooth and monotonic across the bands, which is what a first-order shelf
should produce and is the reason not to reach for a steeper one.

### Where the complexity actually is

The reverb is **8 controls**: one spine, four deviations, one level, one budget, one mode.
The spine
did its job.

The delay is **15** (including Range and all four modulation controls), and tempo sync and
character will both land there. If anything
deserves simplifying next, it is the delay, not the reverb.

That points at the answer to the question this project opened with — whether analog, tape
and digital delay can be *points in parameter space* rather than separate algorithms.
They can, and the mechanism is the one already built: **a second spine.** A `Character`
axis would drive damping cutoff, drive amount, bit depth, modulation depth and BBD clock
coupling together, the same way `Density` drives the six structural settings. Digital at
one end, analog in the middle, tape at the far end, with the individual values still
reachable underneath. The spine module is general enough that this is a second instance of
a solved problem rather than new work.

### Promotion path from tier 2 to tier 1

The six macro-driven controls are the obvious candidates to expose once there is an editor
to put them in, and the form matters: they should become **bipolar trims** added to what
the spine computes, not absolute values replacing it. An absolute would mean the macro
either stops working or silently fights the trim, which is the `set_line_pan` hazard
repeated five more times. A trim keeps the spine primary and makes "Plate, but less
diffuse" expressible without breaking either control.

Per-line pan and per-line time stay in tier 2 regardless. Sixteen of anything needs a
canvas, not a parameter list.

### Two things that are on no tier at all

* **The region readout.** A computed string, not a value. Making it a parameter would
  imply it is automatable and editable, which it is not. It belongs in an editor.
* **Reverb modulation rate**, currently a hardcoded 0.7 Hz inside `DensitySpine::apply_to`. It is
  the one magic number in the whole surface: not user-facing, not spine-driven, not
  derived from anything. It should either earn a justification in the spine's own
  documentation or be promoted to a real control. Flagged rather than left silent.

## Notated regions

The original ask was for hall, plate and room to be *regions accessible in parameter
space* rather than algorithms, and notated.
[`regions.rs`](crates/reverb-core/src/regions.rs) is that. A region is a named **volume**
with a centre and an extent, not a preset, so you can be inside one, inside two at once,
or between them — and every position gets a description.

### Decay is not part of a region

This is the rule that shapes everything else here. A plate at 1 s and a plate at 4 s are
both plates. Decay belongs to the user, it is a *deviation* in the sense this document
has used throughout, and a landmark must never overwrite one that has already been set.

`Coord` therefore has **three** axes — density, size, damping — and no decay axis at all,
so the independence is enforced by the type rather than by discipline. `Region::apply_to`
deliberately leaves decay untouched. `suggested_t60` exists as a starting point and is
explicitly excluded from the distance metric. There are tests for both halves of this:
that applying any region leaves a previously set decay intact, and that every region is
reachable at any decay.

The engine satisfies the same rule independently of the regions: across the whole density
spine, measured T60 stays within 1.68–1.79 s of a 2.0 s request. Nothing the spine drives
is applied more than once per pass through an orthogonal matrix, which is *why* decay
survives the journey.

The one thing that does legitimately move decay is **damping**, because a damping control
is by definition a decay-versus-frequency control. At Cathedral's heavy 2.5 kHz damping
the broadband figure reads 1.50 s for a 2.0 s request, but the calibrated bands land
where they should: 250 Hz at 2.011 s (+0.5 %) and 500 Hz at 1.984 s (−0.8 %). The
requested decay applies at DC, and the gradient above 1 kHz is the damping filter doing
its job. Broadband T60 is the wrong number to judge calibration by.

### The metric has to be perceptual

A plain Euclidean distance over the raw parameters would be meaningless: density is 0–1
and damping is in hertz, so whichever axis has the biggest numbers would dominate. Size
and damping are also *ratio* axes — 1 kHz to 2 kHz is the same musical step as 4 kHz to
8 kHz — so they are compared in **octaves**, and every axis is divided by its own extent
before the distances are combined. Distance 0 is dead centre, 1.0 is the surface, above
1.0 is outside. A test asserts an octave step is the same distance wherever it starts.

### A name has to be earned

Defining regions by measurement makes the naming **falsifiable**. If two landmarks
produce the same echo density and mixing time, they are one region with two names, and
saying otherwise misleads. `--regions` measures every landmark **at the same decay**, so
the comparison isolates what a region actually decides, and checks every pair:

```
  region      dens  size  damp   sugg     NED early   mid   late   mix     T60
  Slapback   0.00  0.50   8000    0.2      0.015  0.031  0.044      -   1.74
  Plex       0.22  1.00   6000    0.9      0.032  0.292  0.591      -   1.79
  Bloom      0.40  1.20   7000    1.2      0.101  0.357  0.869   578ms   1.82
  Ambience   0.55  0.60   9000    0.3      0.353  0.876  0.986   228ms   1.76
  Room       0.68  0.80   6000    0.8      0.550  0.825  1.020   198ms   1.69
  Chamber    0.80  1.10   5000    1.5      0.770  0.881  1.024   258ms   1.69
  Plate      0.97  0.70   9500    2.2      0.905  0.982  1.005    72ms   1.77
  Hall       0.85  1.60   4000    2.6      0.609  0.745  0.960   412ms   1.61
  Cathedral  0.95  2.00   2500    6.0      0.531  0.880  0.918   612ms   1.51

    none: all 9 regions are measurably distinct
```

Mixing time replaces decay as the second discriminator, and it is the right one: it
measures how fast a space becomes diffuse, which is structural, and unlike decay it is
not a user setting. It spans **72 ms for Plate to 612 ms for Cathedral**, with Slapback
and Plex never mixing at all.

**The Plate and Hall rows are the most useful result in this file.** Plate mixes in 72 ms
and Hall in 412 ms, a factor of 5.7, and the difference is in density, size and brightness
rather than in decay — they are measured here at *identical* decay. That is the measured
reason why choosing between "plate" and "hall" from a decay knob never worked. Plate sits
at high density, high damping cutoff and *small* size; Hall at large size and low cutoff.

A `-` in the late column means there was nothing valid to measure, not a measured zero.

### Two names the tests deleted

**Cloud.** Defined at density 1.0, size 1.8, damping 3500 Hz and a 12 s decay, it looked
like a landmark. Strip the decay — which is not part of a region's identity — and its
centre falls **inside Cathedral at a distance of 0.78**. A cloud is Cathedral held for a
long time: a landmark plus a deviation, which is exactly how this design is supposed to
express it. Naming it separately would have implied a structural difference that is not
there.

Note what happened: the *principle* that decay is independent did not just tidy the API,
it deleted a region. That is the point of making the naming falsifiable.

**Ambience** survived, but only as a structure — moderately dense, small, bright. Its
characteristic shortness is a decay choice, which is why its 0.3 s sits in the `sugg`
column rather than in its coordinate.

### Bloom, which the coverage test found

The table began with a test asserting no gap wider than 0.30 along the density axis. It
failed: there was nothing between Plex at 0.22 and Ambience at 0.55 — a third of the
spine with no name. That stretch is exactly the "plex or multi-delay region between delay
and reverb" that prompted this design, one step further along.

Measured, it has a signature of its own: sparse early (0.101), dense late (0.869), and the
slowest mixing time of anything that mixes at all (578 ms). The wash arrives *after* the
first echoes have been heard as events. That is a bloom, so it is called Bloom, and the
name describes a measurement rather than a mood.

### The notation

`notate(coord)` describes any position. Real output:

```
    Plate centre                       Plate
    Hall centre                        Hall
    Plex centre                        Plex
    halfway Chamber to Hall            Hall / Chamber
    hall-sized but plate-bright        49% from Hall toward Chamber
    dense, small, bright               38% from Plate toward Ambience
    nowhere in particular              35% from Ambience toward Room
```

Inside one region it is the name. Inside two it names both, because overlapping is a true
statement about a sound rather than an ambiguity to resolve. Outside everything it reports
the two nearest and the balance between them. A full description of a sound is a region
plus its deviations — "Plate, 2.4 s" — and the region half is what this provides.

**One honest limitation.** The between-landmarks form is a projection onto the two nearest
centres, so it cannot express being outside the volume those landmarks span: a sound
brighter than both of its neighbours reads the same as one between them. For a line of
text that is acceptable; the real answer is a two-dimensional map with a position marker,
which belongs to the editor stretch goal.

### Where the readout belongs

Nothing is wired into the plugin, deliberately. A region name is a *readout*, and the
host's generic UI has no way to show a computed string — making it a parameter would imply
it is automatable and editable, which it is not. This is the clearest argument yet for S2:
the notation exists and is tested, and it needs about thirty pixels to become useful.

## Stretch goals

None of these blocks the main line of work, and all are recorded because the
decision shape matters more than the schedule. S3 is the most likely to get built: it
reuses the most and its feasibility is settled by arithmetic rather than by a research
question. S1 is the least likely, for the reason its own section gives.

### S1. Reaching a spring reverb sound

"Spring: the clearest thing that cannot be a toggle" above explains why a spring is not a
point in the current parameter space: every delay line here has **constant group delay**,
and a spring is defined by *dispersion* — group delay that varies strongly with
frequency. No coefficient choice in the present structure produces it.

The stretch goal is not "add a spring algorithm". It is to find out whether the existing
per-line allpass machinery can reach it, because the building block is already the right
one and only the quantity and grading differ:

| | Reverb line | Spring |
| --- | --- | --- |
| Delay lines | 8–16 | 1–3, long |
| Allpasses per line | 1–2 | ~50–100 |
| Allpass coefficients | one shared value | **graded profile** |
| Scatter | high | low |
| Target | high mode density | dispersion curve |

A concrete path, roughly in order:

1. **Make the cascade length a parameter.** `DIFFUSERS_PER_LINE` is currently a
   compile-time constant of 2. Raising the ceiling to ~64 per line and making the active
   count a runtime value is the enabling change, and it is a small one.
2. **Give the cascade a coefficient profile** rather than one shared `g`: a curve over
   the cascade index, for both the gains and the allpass delays. This is what shapes the
   dispersion, and it is the part that needs real design work.
3. **Add group delay to the measurement harness.** This is the prerequisite, for the
   same reason the echo-density estimator is a prerequisite for the spine: the target is
   a *curve*, and tuning a curve by ear does not converge. Group delay means unwrapped
   phase, so this is the first thing in the project that genuinely wants an FFT, and
   therefore the first justified case for a dependency like `realfft`.
4. **Validate against the chirp.** An impulse through a spring produces an audible
   glide. The measurable version is the instantaneous-frequency ridge over time — a
   spectrogram ridge with a characteristic slope and a transition around 3–4 kHz.
   Getting that ridge to the right slope is the pass/fail criterion.
5. **Clank stays a separate toggle**, like tape hysteresis: a nonlinearity, not a
   coefficient.

Published dispersive-delay-line models (Välimäki and others) are the reference point for
step 2. Worth reading before designing the profile rather than after.

The honest risk: this may end up wanting so many allpass sections per line that it is
effectively its own engine sharing a primitive, rather than a corner of the same space.
That is an acceptable outcome, but it should be discovered by measurement rather than
assumed in either direction.

### S2. A real editor — MVP built

**Status: the MVP exists.** `nice_plug_egui`, three columns laid out by signal flow, all 30
parameters as `ParamSlider` widgets so host gesture reporting works, resizable window with
its size persisted alongside the parameters. Density and Decay are placed adjacent to make
their independence visible. See `crates/reverb-plugin/src/editor.rs`.

What remains is the interesting half, and all of it needs a canvas rather than a list: the
region map with a position marker (M4 in the backlog), per-line pan and time editing (D5),
and possibly a live echo-density or decay readout. The two constraints below still apply to
that work.

(Historical: this survey was taken against nih-plug, before the project moved to the
nice-plug fork. The adapters carry the same names with `nice_` in place of `nih_`, and
Slint and Vizia adapters have since been added.)

Confirmed available: nih-plug ships three GUI integrations, all present in the revision
this project already depends on and all with working examples in its `plugins/examples`
directory:

| Crate | Toolkit | Character |
| --- | --- | --- |
| `nih_plug_egui` | egui | Immediate mode. Trivial custom painting, fastest to prototype, generic-looking. |
| `nih_plug_vizia` | Vizia | Reactive, CSS-like styling, femtovg drawing. The most used in the nih-plug ecosystem and the best route to something polished. |
| `nih_plug_iced` | Iced | Declarative and Elm-like. Custom canvas work is more verbose. |

All three sit on `baseview` for cross-platform plugin windowing.

**Recommendation: egui first, vizia if it ships.** This project's UI problem is not laying
out 29 sliders neatly, it is drawing things that do not exist as sliders at all:

* the parameter-space map with notated regions, and a marker for where you are;
* the 16 lines as a time-versus-pan scatter, which is the only legible way to present
  per-line overrides;
* the live EDC curve and measured T60-per-band, which the harness already computes;
* the feedback matrix as a heatmap, which makes the scatter axis self-explanatory.

Those are all custom painting over live state, which is exactly egui's strength and
exactly where a declarative toolkit costs the most effort.

**Two constraints to hold onto when the editor arrives:**

1. **The generic UI is a forcing function, not a limitation.** The rule that every
   parameter must be a named, ranged, formattable value is what has kept the parameter
   set honest. An editor must not become a way to smuggle in state that cannot be
   automated or saved. Anything the editor can change should still be a `Param`.
2. **Visualising DSP state needs a lock-free path.** Parameters come for free through
   `Params`, but the matrix heatmap, EDC curve and density readout are *internal state*
   on the audio thread. Those need atomics or a triple buffer written from `process` and
   read by the editor — never a lock, and never a channel that can allocate.

### S3. Micropitch: one or two detuned voices

One or two voices detuned by a small amount — roughly ±5 to ±30 cents — panned apart and
summed with the dry signal. The classic Eventide setting is one voice down and one up by
about the same amount, each with a short delay, which thickens and widens without the
obvious wobble of a chorus. It is the most immediately useful of the three stretch goals
and the most likely to get built.

**Why this one is achievable: the arithmetic is on our side.** A pitch shift is a delay
line read at a rate different from the write rate. The read pointer drifts by
`|1 - ratio|` samples per sample, so with a finite window it must periodically jump back
and crossfade — the splice, which is where every artifact comes from. The splice period is
`window / |1 - ratio|`, and for small detunes that is enormous:

| Detune | Ratio | Drift per sample | Splice period (2048-sample window) |
| --- | --- | --- | --- |
| 9 cents | 0.994815 | 0.005185 | **8.23 s** |
| 17 cents | 0.990228 | 0.009772 | 4.37 s |
| 25 cents | 0.985663 | 0.014337 | 2.98 s |
| 1 octave | 0.500000 | 0.500000 | 0.085 s |

A full harmonizer at an octave splices **96 times more often** than micropitch at 9 cents.
That is the entire difference in difficulty. Pitch shifting is hard because splicing is
hard; micropitch barely splices, so even a plain raised-cosine crossfade between two read
pointers half a window apart is close to inaudible. This is the opposite situation from
the spring, and the reason to expect this one to work.

**What it reuses.** Almost everything. `DelayLine` already has the three fractional taps,
per-line pan already lives in the output vector, and the delay section already modulates
read pointers. The single new primitive is a *ramped* read pointer rather than an
oscillating one, plus the splice crossfade — one small module, two taps per voice.

**Imperfect tracking is a set of parameters, not a model.** This is the part of the
request that shapes the design, and it lands well. The reason old units sound better is
not mystery: they were delay-line splicers rather than pitch-synchronous trackers, and
their artifacts are musically useful. Each of those artifacts is already a coordinate we
have or can add:

* **Interpolation quality.** The degradation ladder is already three functions in
  [`delay.rs`](crates/reverb-core/src/delay.rs): `tap_cubic` (0.8 % loss at 6 kHz),
  `tap_lerp` (7.6 %), and `tap` (no interpolation at all). Linear interpolation's gain at
  Nyquist is `1 - 2f`, so as the read pointer ramps, the high end pumps in and out at the
  drift rate — a slow, signal-dependent HF shimmer that is characteristic and that cubic
  interpolation removes. Choosing a worse tap is the knob.
* **Crossfade length**, as a fraction of the window. During a crossfade two copies at
  slightly different delays sum, which is a brief moving comb filter. Shortening the
  crossfade makes the splice more audible as grain; lengthening it makes the comb more
  audible as thickness. This is a genuine trade with no correct answer, which is exactly
  what a parameter is for.
* **Detune drift.** Real units did not hold an exact ratio. A slow random modulation of
  the read rate, with its own depth and rate, reproduces that — and this is close to what
  the existing modulation already does, differing only in being non-periodic.
* **Bandwidth and bit depth**, which the planned character blocks already cover.

So the vintage end is reached by *degrading* controls we have, not by adding an operator.
That is the structural reason this fits the continuum and the spring does not.

**Placement is four different effects, and they should not be conflated:**

| Where | What it is |
| --- | --- |
| Parallel to dry | The H949 micropitch doubler. Widening and thickening. |
| Before the FDN | A detuned, widened source feeding the tank. |
| **Inside** the FDN loop | Shimmer. Each pass shifts again, so the tail drifts inharmonically. |
| Per line, different per line | A decorrelation tool that breaks up modal ringing. |

The parallel case is what was asked for and should be built first. The in-loop case is the
most striking and the most dangerous.

**Two caveats, both already learned here:**

1. **Pitch shifting inside the feedback loop breaks the T60 calibration.**
   `util::feedback_gain` assumes the loop is frequency-preserving: it computes a gain from
   the loop length and relies on the damping filter attenuating each pass by a known
   amount. A downward shift walks energy toward the low end, where the damping one-pole
   attenuates *less*, so the tail rings considerably longer than requested. An upward shift
   walks energy into the damped region and dies early. Measured T60 would diverge from the
   request as a function of detune, which the harness would show immediately. The in-loop
   variant therefore needs either a shift-aware gain or an explicit statement that decay
   is approximate there.
2. **The window lengthens the loop.** Exactly the allpass problem fixed in `fdn.rs`: a
   pitch shifter in the feedback path adds its window delay to the loop, and the decay
   gain must be computed from the whole loop. The lesson is already in the code; it just
   has to be applied again.

**Measurement needed**, and it is modest — unlike the spring's need for an FFT:

* **Cents error**: feed a sine, measure the output frequency, compare with the requested
  ratio. A zero-crossing or autocorrelation period estimate is enough at these accuracies.
* **Splice audibility**: the artifact is periodic at `window / |1 - ratio|`, so its level
  can be read directly by looking for energy at that period.
* **T60 versus detune**, for the in-loop variant, using the harness that already exists.

**The risk** is smaller than the spring's and worth stating anyway: micropitch summed with
dry is a comb filter whose notches move. On sources with strong low-frequency content that
can thin the bass in a way that is obvious in mono. The usual answer is to high-pass the
shifted voices, which is one more parameter rather than a redesign.

## Status

Built and measured: variable-N FDN (1-16 lines) with per-line allpass diffusion and
continuous per-line pan; the orthogonal mixer with its scatter axis and ping-pong
topology; the density spine; nine notated regions; in-loop bass multiply and a post
Butterworth filter pair; normalised echo density and T60-per-band measurement; stereo
delay with flange-capable modulation; verified across 44.1-192 kHz; VST3 and CLAP
bundles with a working editor, channel modes and eighteen presets. 48 plugin parameters,
145 tests.

Outstanding work is tracked in **[BACKLOG.md](BACKLOG.md)**, which is the single list.
This file holds the reasoning behind the items rather than the items themselves.

See [README.md](README.md) for layout and current measured behaviour.

> Note: written while the density spine was simply `Spine`. "The spine" in this
> document means the density one unless it says otherwise; the code now calls it
> `DensitySpine`, alongside `CharacterSpine`.
