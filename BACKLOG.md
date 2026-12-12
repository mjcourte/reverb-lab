# Backlog

Everything outstanding, in one place. [GOALS.md](GOALS.md) holds the reasoning; this holds
the list. An item is **Ready** only if the design question behind it is settled and the
measurement to validate it already exists.

Status at the time of writing: 48 plugin parameters, 145 tests, zero warnings, a working
editor, VST3 and
CLAP bundles building, verified across 44.1–192 kHz.

---

## Ready to build


**R23. Asynchronous per-line modulation rates.** The line LFO is a single oscillator
with a per-line phase offset, so all sixteen lines sweep at the same rate and their
motion is correlated. Several slow LFOs at slightly different rates is the standard
answer and is a few lines of code. The `throb` and `ringing` tools already measure what
it should improve, so it is testable rather than a matter of taste.

**R24. Input diffuser chain: count and delays.** Four allpasses, at the bottom of the
4-to-8 range the literature suggests, and R16 showed the per-line chain gained a lot
from going to four. The delays are also not mutually prime in samples — 228, 172, 611,
446 at 48 kHz, three of them even. Specified in milliseconds, so primality cannot hold
at every rate, but the shared factor of two is avoidable.

**R25. Shimmer: an octave shifter in the feedback path.** The micropitch block is the
groundwork, but an octave splices every 43 ms against 9.6 s at nine cents — 190 times
more often — so the splice artefact that micropitch gets to ignore becomes the entire
problem. Needs a real pitch shifter, not a detuner with a bigger number.

**R26. Bloom: an envelope follower on the input driving feedback or pre-delay.** A
swelling attack rather than an immediate one. Adjacent to R18's gate/expander — both
want an envelope follower, so build one and share it.

**R27. A Dattorro figure-eight architecture.** Not a third `Topology`: that enum selects
the mixing matrix within an FDN, and the figure-eight is a different network shape — two
cross-coupled allpass loops with specific pickup taps rather than an N×N matrix over N
delay lines. It belongs beside `Fdn` as a sibling, sharing the blocks but not the
structure. The largest item on this list and the one most likely to pay for itself,
since it is the topology behind most plate and hall algorithms worth copying.
**R22. Rings of two skew under input focus.** Four rings over eight lines gives two
members each, and a ring of two has two positions, opposite each other. One holds line 0,
input focus sends everything there, and the image leans that way — +0.22 right-heavy, the
one case the pan rework did not improve. No pan pattern fixes it. The options are
spreading input focus across the ring entry points, or dropping rings of two in favour of
ping-pong, which is what they already are. The second is half of what R11 originally
proposed and is still open.


**R19. The density macro zippers.** Audible stepping when the control moves. It drives
six settings at once and several of them are not smoothed, so this is probably a missing
smoother rather than a block-rate problem. Needs identifying per target rather than
smoothing everything by reflex.

**R20. Does channel mode break the ring handoff?** Open question: with one ring, does the
stereo input start two lines at once rather than letting the circuit hand off from a
single entry point? Ruled out as the cause of the pan skew — left-only input measured
identically to both channels — but that only settles the balance, not whether the
circulation feels right.

**R21. Should density drive the delay-to-late send?** In pure delay mode with the send at
zero, density changes nothing audible, which makes the headline control look broken.
Either the macro should open the send, or the interaction needs to be visible in the UI.

**Damping is a one-pole low-pass** (`OnePoleLp`), applied once per pass through each
line's feedback path, with a `LowShelf` beside it for the bass multiply. Not a high
shelf. Recorded here because it was asked and the answer is one line.



**D1. Resolved.** The reverb modulation rate was a hardcoded 0.7 Hz; it and the depth are
now exposed as parameters, and the depth cap was raised from 0.0375 ms to 0.5 ms after the
arithmetic showed the old figure was 0.29 cents of pitch deviation, i.e. inaudible.

**D2. `set_line_pan` is silently clobbered by `set_pan_spread`.** The ordering rule is
macro first, overrides second, and it is documented — but if per-line pan ever becomes a
plugin parameter it needs a real override flag instead.

**D3. Bass multiply does not reach its full multiplier well below the crossover.** A
first-order shelf at 400 Hz delivers 1.82x of a requested 2.0x at 125 Hz. Correct
behaviour, but a steeper shelf should be offered if the gradient turns out to be limiting.

**D4. No wet width control.** Mid/side width was removed when pan spread took over
imaging. Pan spread is the right mechanism for the *reverb*, but there is now no width
control over the combined wet path including the delay. Consider a post M/S trim.

**D5. Per-line pan and per-line time are core-only.** Correct until there is an editor;
sixteen of anything needs a canvas.

**D6. Broadband T60 drifts with sample rate** (1.74 s at 44.1 kHz to 1.52 s at 192 kHz).
Not a bug — the statistic integrates a wider spectrum at higher rates — but it means
broadband is the wrong number to quote and the per-band table should always be preferred.

---

## Measurement and tooling

All four measurement items are done; see `## Done`. What they leave behind is a tool for
the spring stretch goal (M1, M2) that has been validated against analytic cases, and a
standing lesson from M2 overturning M3: a single measurement method is a hypothesis, not
a result.

---

## Performance

**P1. SIMD across lines, not a block transpose.** Measured under R13 rather than guessed.
At 16 lines with four diffusers the network costs about 316 ns a sample, which fits as 29 ns
fixed for the input diffuser chain, 16 ns a line, and 36 ns of matrix. Per-line work is
roughly 80 % of it.

The block transpose the ticket used to propose cannot apply: it vectorises across time, and
an FDN is a feedback network, so sample k+1 does not exist until sample k has been mixed and
written back. The parallelism is across lines.

Not memory-bound, which was worth checking because it would have ruled the whole thing out:
eight times the delay memory costs about a tenth more time, because every read and write head
advances one sample per sample and sixteen linear streams are what prefetchers are for. What
is left is dependency-chain latency — delay read, damping pole, shelf, four allpasses in
series — and four lanes carrying four independent lines is the case SIMD is good at.

Needs the per-line state turned inside out, one array per filter over lines rather than one
filter per line, and the delay buffers interleaved so a lane is contiguous. `wide` is the
crate for it: portable `f32x4`/`f32x8` on stable, `no_std` by default. A large change for
1.5 % of a core becoming perhaps 1 %, so still not urgent — but now for a known reason.

---

## Stretch goals

Detailed in [GOALS.md](GOALS.md). S2 (editor) and S3 (micropitch) have both been cleared:
micropitch is built, and the editor is no longer a goal with an end — it is continuous
improvement from here, so its remaining work lives in the ordinary list above rather than
as a stretch item.

**S1. Spring reverb.** Least likely, and its section explains why: every delay line here
has constant group delay, and a spring is defined by dispersion. Reachable only as a far
corner — one line, ~50–100 graded allpasses. M1 and M2 are now built and validated, so
the tools it needed are waiting; the work itself is not started.

---

---

## Done

**R12. Docstring cleanup, and an ADR archive to cut into.** The headline result was not
volume — 118 prose lines, about 4 % — but five claims that had silently stopped being
true: the FDN diagram said two diffusers after R16 made it four; the density staging
diagram showed line counts R11 removed and a modulation depth 3.6x the constant; the
micropitch splice table was computed with a 42.7 ms window against a 50 ms constant, so
every figure was wrong by a sixth, and the header also held an unfinished sentence
contradicting the line after it; the mixer header justified a dense matrix by a line count
R11 had removed, claimed the matvec "vectorises perfectly" when R13 found it was not
vectorising at all, and called the delay reads scattered when P1 found them linear.

Every one read as authoritative. Stale tables are now replaced by the identity that
generates them or a pointer to the bin that measures them, and diagrams name constants
rather than values. Diagrams, equations and citations are explicitly exempt from trimming.

`docs/adr/` is the other half: eleven records holding the reasoning the comments no longer
carry, including rejected alternatives whose code is gone and whose figures cannot be
regenerated. Comments point at ADR numbers. Remaining volume is mostly inline comments in
`fdn.rs`, `stereo_delay.rs` and the plugin, which this pass did not reach.

**R13. Const generics, not `glam`.** `glam` stops at `Mat4` and the mixer is up to 16x16,
so it could only have been a block decomposition — more code, which was the argument
against. The cost was the runtime loop bound, not the arithmetic: fixing the row bound
alone changed nothing (70.29 against 70.44 ns), fixing the column bound nearly halved it.
Dispatching once a sample to a const-generic body wins at every line count — 2.8x at four,
1.9x at eight, 1.8x at sixteen — with five instantiations covering everything R11's
powers-of-two line counts allow. No dependency. The `matvec` bin keeps the losers too.

Also resized P1 from a guess to a measurement: see its entry.

**R18. Gate and downward expander, with an envelope follower R26 can share.** Threshold,
range, ratio, attack, hold and release, in either of two positions: across the wet output
for the gated-reverb sound, keyed from the dry so the tail is chopped rather than merely
shortened, or ahead of the effects for a dynamic feed. The dry path is untouched in both,
via a separate `fed_*` copy. Hysteresis is a fixed 3 dB and stereo is linked, neither
exposed, because the alternatives have no use. Gate and expander are one ratio knob rather
than a mode switch: by 8:1 the curve is already at the range floor. The `gate` bin records
that a time knob is a one-pole time constant, so the 10–90 % figure is 2.2x larger, and
that hold overshoots by a constant 19.5 ms — the detector's own fall, not a scaling error.

**Found while doing it: a panic path in `process`.** `send_r`, `din_l` and `din_r` were
sized once at construction and never in the resize list, while the guard measured only
`dry_l`. A host negotiating a block over 16384 passed the guard and indexed off the end.
Fixed both ways — all buffers on the list, and the guard now takes the shortest buffer, so
a future omission refuses the block instead of crashing. The sizing was extracted so a
test could reach it at all.

**R14. Hover text on all 48 controls.** Keyed on each parameter's own `name()` rather
than passed in at the call site, so `every_parameter_explains_itself` can walk
`param_map()` and fail with the names it cannot find — a parameter added with no
explanation is a failing test rather than a silent gap. That check also wrote the table:
run against an empty one it listed all 48. Attached to the whole row, so hovering the
control explains it and not just the label. Says what a control does and what it
interacts with, never its range, which the slider already shows. The Lines (Max) and
Input Focus notes moved onto their controls; the slider-gesture note stayed and now
mentions that hovering works. Notes went 180 px to 88, leaving column three tallest by 62
rather than 154. Not verified by eye: the test proves the text exists, not that a tooltip
draws.

**R15. No macro trait; a shared test harness instead.** The three macros have no
polymorphic call site — different target types, different `apply_to` arity — so a trait
would dispatch nothing. The duplication was in the tests: three hand-written
monotonicity loops, each spelling out every leg's direction by hand with its own
tolerance convention. Each macro now has one `legs()` feeding two shared checks,
`each_leg_moves_as_declared` and `every_leg_stays_within`, so a new leg is covered by
both as soon as it exists. Directions are declared rather than inferred, since inference
would pass a leg that reversed its meaning. Verified by four mutations, all caught; the
one that matters is a leg missing from the table, which the old tests ignored silently.

**R16. Four allpasses per line, not two.** Measured rather than argued: mixing time at
16 lines and full density goes 155, 150, 95, 55 ms for counts 1 to 4, and density at
50 ms goes 0.637, 0.765, 0.919, 0.962. Cost is 242 to 341 ns/sample, which is 1.21 % of
a core becoming 1.64 %. At density 0.5 on eight lines, one and two diffusers never reach
the mixing threshold at all.

Mixing time is a threshold crossing and jumps about; density at a fixed time is
monotonic, so the decision rests on that. Measured T60 drifted from 1.68-1.79 s to
1.64-1.74 s against a 2.0 s request — a pre-existing bias slightly worsened by the
longer loops, and a real cost. The clean end is unaffected: density 0.0 to 0.2 still
never mixes, which is what it is for.

The `diffusers` binary keeps the measurement. The count is still a compile-time constant
and sweeping means rebuilding, which is deliberate: a runtime knob is a design decision
that the measurement did not call for.

**R17. Lo-fi digital tail whistle.** It was the sample-and-hold's own image at `fs/factor`
— 15.4 kHz at the preset's downsample of 3.03 — not aliasing and not the filter corner,
both of which sit at half that. The anti-alias filter in front could never have touched
it: the images do not exist until the hold creates them. Decimation needs a filter before
*and* reconstruction after, and only the first half had been built.

```
  peak above 4 kHz     before      after
  frequency            15404 Hz    4963 Hz
  level                -104.0 dB   -125.0 dB
  relative to tail      -32.0 dB    -52.6 dB
```

The first attempt at measuring this found nothing: taking the loudest bin in the quiet
window reports the tail, because the loudest thing in a decaying tail is the tail. The
search has to start above the signal.

`the_hold_holds_for_as_long_as_it_says` was retired — reconstruction smooths the
staircase away, as it does in a real sampler, so run lengths are no longer observable at
the output. Replaced by a test of the image itself, now 70-77 dB down.

**R11. Line counts are powers of two.** Both halves, and the enum was the less important
one: the density spine snapped its own count to the nearest **even** number, so it
produced 6, 10, 12 and 14 regardless of what the enum offered. It snaps to a power of two
in log space now, and `set_max_lines` floors an awkward ceiling rather than accepting it.

The stated justification was wrong. `effective_groups` already guaranteed the divisor, so
uneven division never reached the pan maths. The real benefit is that the reduction it
performs is *silent*: six lines with four rings gave three rings while the control said
four. Every expressible request is now honoured exactly, with a test across every
density, ceiling and ring count.

**Ring pan skew, properly this time.** The earlier entry under this heading was wrong: it
fixed an unreachable state, because the test that found it called `ring_pan` with a raw
group count that `effective_groups` never produces. Through the real path the mean pan
was already zero — and a mean was the wrong statistic regardless, since the walk decays
and whatever it visits first is loudest. Rendering the impulse response found the symptom
at once: +0.498 right-heavy under input focus, because `cos(0) = +1` puts every ring's
first member hard right, exactly where the input enters.

```
  rings    cosine    sine    star polygon    sine + per-ring rotation
      1    +0.405   +0.234         +0.274                      +0.064
      2    +0.305   +0.128         +0.305                      +0.128
      4    +0.224   +0.224         +0.224                      +0.224
```

Sine starts the circuit centred; rotating each ring by its index stops every ring
beginning at the same pan. The star polygon was an attempt to stop the sweep being
lopsided under decay and made it worse. Rings of two are unimproved and are now R22.

**R10. Renamed `spine` to `density`.** Module `spine` → `density`, type `Spine` →
`DensitySpine`, parallel with `character::CharacterSpine`. `Density` alone was rejected:
the type already has a `density()` method, and `Density::density()` reads like a mistake.

The collision was real and already in the code — the plugin's `process` had
`let spine = CharacterSpine::new(..)` shadowed by `let spine = DensitySpine::new(..)` in
the same function. Locals became `density_spine` rather than `density`, because six files
already use `density` for the scalar the spine is set from. `--spine-sweep` is now
`--density-sweep`.

Prose that says "the spine" where context already settles which one was deliberately left
alone. A blanket substitution would have been wrong in at least one place: the character
section's "the flavour decides what the spine drives" is about the character spine, and
rewriting it to "density spine" would have turned a correct sentence false.

**Digital character's late noise.** Reported from dogfooding as "expected artifact from
bit reduction?" The answer is no. Isolating aliasing with a single tone above the fold
point — the only measurement here a steeper filter cannot win by removing more signal —
the one-pole anti-alias filter was giving 4–6 dB of suppression, next to nothing, so most
of what was audible was folded content recirculating in the loop rather than quantisation
noise. A 4th-order Butterworth at the same corner suppresses 8.6–23 dB more:

```
  factor   input    folds to    one pole    Butterworth   gain
       2    17280       6720         -4.1         -27.1    23.0
       3    11520       4480         -5.0         -17.9    12.9
       4     8640       3360         -5.5         -16.0    10.5
       8     4320       1680         -5.9         -14.5     8.6
```

Two earlier versions of this measurement were wrong and worth recording. Band-splitting
the tail read the same noise for a clean 24-bit path as for 8 bits, because a one-pole at
2 kHz leaves most of a 1 kHz tone in its own residual — it was measuring signal.
Subtracting a clean run then scored the *better* filter worse, because a steeper filter
legitimately darkens the tail more and the metric could not tell that from added noise.
Only the fold test answers the question asked. Quantisation noise does still rise relative
to a decaying tail, and that part is the effect working as intended.

**Ring pan skew (superseded).** An earlier fix under this name addressed a state the
mixer prevents; see the entry above for what was actually wrong. `ring_members` is kept
because it is correct and makes the intent explicit, but it fixed nothing observable.

**Fonts, after the nice-plug move.** The migrated editor rendered every glyph as a tofu
box: layout correct, sliders and toggles in place, no text anywhere. `default_fonts` is
not a default feature — egui 0.37 has `default = []` and the font data is opt-in — and
nice-plug-egui takes egui with `default-features = false`. Adding plain `egui = "0.37"`
during the migration enabled nothing, because enabling an empty default set enables
nothing. Fixed by asking for the feature by name. Found by dogfooding, not by a test: no
test in this project renders a glyph.

**S3. Micropitch.** Done. A few cents of detune, opposite on each side, on the summed wet
path. Two sign errors caught by measurement, both recorded in the README: a growing delay
*lowers* pitch, and the downward side is the reciprocal of the upward one rather than its
mirror. Accurate to 0.05 cents from 1 to 50 cents.

**M1. Group delay versus frequency.** Done, and the backlog note was half wrong: it needs
the FFT but not unwrapped phase, which is what made it tractable. Validated exactly
against a pure delay and against the analytic mean of a Schroeder allpass cascade. A claim
in it had to be retracted between writing and reading the output — allpasses are flat in
magnitude, not in group delay, and the swing is the diffusion.

**M2. Instantaneous-frequency ridge.** Done. 0.00 % error on a known chirp slope, and it
immediately overturned M3's reading of the 110 Hz case: the mean pitch is right and the
tap gap biases the zero-crossing count rather than the pitch. The argument for building it
rather than declaring M3 sufficient, made by it finding something.

**M3. Cents error.** Done. Zero crossings, no FFT, accurate to thousandths of a cent on a
clean tone — and, per M2, the wrong instrument for a two-tap shifter's output.

**M4. Region map.** Done, in the editor. Three axes onto two, with membership coloured by
the real three-axis distance so the projection cannot mislead about what you are inside,
and the damping axis on a side strip rather than dropped.

**Moved from nih-plug to nice-plug.** The project had been on an unpinned git dependency
on nih-plug, which has gone quiet; nice-plug is the community fork that carried on and is
published to crates.io, so the dependency is a version now rather than whatever `main` was
that day. Five identifiers across six files, plus four documented breaking changes:
`initialize()` became `activate()`, the editor became an associated type instead of a
boxed trait object, the egui adapter's two closures became a `NiceEguiApp` trait whose
`build` gets the `GuiContext` once rather than per frame, and free repainting is gone in
favour of a `RepaintNotifier`. Two costs: `egui` is now a direct dependency pinned to the
adapter's 0.37, and window size is no longer persisted with preset state, which the
framework dropped deliberately and which fails to compile rather than silently doing
nothing. All 140 tests passed through it untouched, none of them knowing what a framework
is.

**Character blocks (was R5).** Drive, bit reduction, sample-rate reduction and a
bucket-brigade clock coupling, all inside the feedback loop, which is where the design
lives. GOALS' claim held: in-loop quantisation noise accumulated +3.18 dB from repeat 2 to
6 where a post quantiser moved +0.04 dB, and the first repeat is bit-clean in the loop
because it never enters the feedback path. The BBD coupling moves brightness fourteenfold
across 50 to 400 ms where static damping does not move at all.

Three things only measurement caught. Rounding in the quantiser is a limit cycle: one step
fed back at any gain above 0.5 rounds straight back to one step, and a 4-bit tail sat at
0.1125 for ever, so it truncates now and accepts a deadband. The `tanh(g*x)/g` saturator
has unity small-signal gain but a ceiling of `1/g`, so at drive 12 the loop could not
exceed 0.083 and the echo was crushed, not driven; a threshold saturator fixes both ends.
And an in-loop saturator bounds its own loop, which earns feedback past unity: at 1.5 over
forty repeats a linear loop would reach 1e7 and this settles at 1.338.

One claim of mine was wrong. In-loop saturation does not make distortion grow as the echo
dies -- a compressive shaper distorts in proportion to level, so a decaying echo gets more
linear each pass, measured falling from 0.435 to 0.340. What the placement buys is the
bounded loop, not more distortion.

**Character spine (was R4), and the answer is no.** The project opened by asking whether
analog, tape and digital could be points on one axis. They cannot. Density works as an
axis because its ends differ in degree; these differ in kind -- a bucket brigade has no
quantiser, a digital rack has no clock-coupled filter, tape has neither and has wow that
neither has. A line through all three would spend its middle on eight-bit bucket brigades.
So it is a flavour and an amount: one discrete choice of which blocks apply, one continuous
fitted axis of how much, clean at zero for all three. A test asserts each flavour touches
only the blocks its medium has, so if they blur the discrete dimension will say so.

**Matrix modulation (was R3).** The mixer is orthogonal at every setting of its axis,
so moving that axis rotates the state vector without resampling anything. Measured on a
settled 4 kHz tone: matrix modulation costs 0.082 cents of pitch spread per per cent of
envelope movement against delay modulation's 2.28, about 28 times less. Energy holds to
+0.08 dB at full depth across all three topologies, which is the real losslessness test —
the steady-tone level and the fitted T60 both move for reasons that are not leaks. The
backlog called this the most promising of the three and it was right.

It also corrected an earlier overclaim here. Delay modulation compounding was written off
as "simply wrong" on the strength of a throb measurement; it is wrong for the envelope and
right for pitch, where 0.5 ms produced 59.7 cents of spread against the 3.8 cents a single
pass predicts. Fifteen times over. The modulation default is now 0.15 ms.

And it found a crash: centring a swing of `depth` inside a 0..=1 axis needs
`clamp(depth, 1 - depth)`, whose bounds invert above 0.5 and panicked the audio thread at
full depth. Half the axis is the most a symmetric swing can use.

**Freeze (was R7).** Infinite hold with the loop's three losses bypassed rather than set
to unity, since the decay gain is an exponential in each line's own loop length and no T60
makes them all exactly 1.0 at once. Nearly free, as predicted, because the mix is
orthogonal. Two things measurement caught: a fractional read is an interpolation and so a
mild low-pass on every pass, which cost 5.82 dB a minute at a fractional size against
+0.06 dB at an integer one, where the prime delays make every read exact. Stopping the
modulation and rounding the read positions while frozen — under a cent of shift, once —
brought that to -0.01 dB a minute at any size.

**Tone spine, retiring three controls (was R9).** Damping, Bass Multiply and Bass
Crossover are replaced by one Tone macro, warm to even, geometric on every leg and fitted
through the preset landmarks (tone 0.17 reproduces Cathedral's 1.6x bass and 267 Hz
crossover, asserted by test). Loop damping is held at or above 7 kHz across the whole
sweep, also asserted, because loop damping is what makes a tail throb; brightness stays
with the post low-pass, which darkens without narrowing the decaying band. Hall and
Chamber had been reaching into the throbby band and now take their darkness outside the
loop: 21.3 to 16.4 %, and 36.6 to 30.6 %. The cost is that dark decay with neutral bass is
no longer expressible, which is inherent to collapsing three controls into one.

**Dogfooding round: pan balance, throb, per-line feedback, preset tuning.** The pan
pattern was left-biased at every line count (sum -0.70 at two lines) because magnitude
ramped with the index while odd indices took the minus sign; now paired and summing to
exactly zero, which fixed both the left-channel bias and Circulating sitting on one
position. Built a throb measure and found in-loop damping, not modulation, causes the
Cathedral wobble: 17.3 % at 2.5 kHz against 7.4 % at 18 kHz, because a narrowband tail has
a fluctuating envelope by nature. Damping gently in the loop and darkening in the post
filter took Cathedral to 10.6 %. Added per-line delay feedback with the exponent rule for
matching tails, tempo-locked Dual Mono, a Cloud preset, Tape Echo depth cut from 26.7 to
3.6 cents, Slapback committed to a single repeat, reduced line ceilings where the late
network is silent, and a derived editor height after sync rows pushed Modulation off.

**Tempo sync (was R6).** Sync plus a division per channel, 1/32 to 1/1 with dotted and
triplet variants, from the host transport with a 120 bpm fallback. The two open questions
are answered in the code and the README: offsets stay a percentage of the synced time,
which is swing; and the clamp is the delay capacity rather than the Delay Range, since
Range is only a curve for the manual knob. Divisions tested against hand-checkable values
at 120 bpm and as relations, so a wrong constant cannot pass by matching a wrong
expectation. Added a Dotted 8th preset.

**Continuous ring (was R8).** Ring Amount sweeps the identity to the full ring, orthogonal
throughout. The item claimed the sign flip gives determinant +1 "at every n"; it does not,
and the check that seemed to confirm it had only been run at even n. Plain cycle for odd
lengths, signed for even, exactly one a rotation at any length, now asserted by test. The
interpolation is closed-form, and needed the principal argument: taking the raw angle left
the orthogonal group and gave an all-zero matrix at two lines, which the test caught.

**Ring separation, finishing Dual Mono (was R2b).** Pan now follows the ring, so each
ring collapses onto its own place in the field; the input side needed nothing new, since
input placement already works by pan. Two real bugs surfaced on the way, both caught by
the isolation test: the side path was injected undiffused so it could not cancel against
the time-smeared mid (-4.4 dB bleed, now below -120 dB with a matching second chain), and
contiguous rings gave one side all the short delays and the other all the long ones (1.69x
level difference, now 5 % with strided rings). Dual Mono forces separation on.

**Rings topology (was R2).** `Topology::Rings { groups }`, with exact energy containment
(tested across seven line/group combinations for three laps), orthogonality at every count
so decay never moves, nearest-divisor fallback, and bit-identical output to the old
ping-pong at one group. Exposed as 1/2/4/8 Rings. **Its recorded prediction was wrong**:
density is flat across group counts, because the per-line allpasses make the density, not
the mixer. What rings change is the stereo image, and narrower with more of them (L/R
0.355 at one ring, 0.596 at eight).

**Ping-pong, width, and the modulation cap.** A ping-pong delay needs a mono source,
feedback that crosses, *and* the input entering one side; the third was missing, so
symmetric input made the two lines identical and the result mono. Added Delay Input, and a
test asserting repeats alternate sides one delay apart. Promoted Width out of the density
macro, which had squeezed pan spread to 0.300 at the density the circulating preset uses.
Raised the modulation cap 20x and exposed reverb depth and rate. Measured that the late
tail is already as diffuse as ideal noise (29.9 % against 29.6 %), so diffusion was not
the lever.

**Channel modes and presets.** `ChannelMode` (Mono->Mono, Mono->Stereo, Stereo->Stereo,
Dual Mono), since REAPER has no mono tracks and the plugin cannot otherwise tell a mono
source from stereo material. Stereo input reaches the late network through a mid/side
split scaled by each line pan: a hard-left impulse measures 4.62x louder on the left
against 1.11x when summing, and is bit-exact the old behaviour at zero. Plus thirteen
named presets, each a complete snapshot, with the reverb ones on the measured region
coordinates. Also segmented-button selectors for small enums.

**Editor MVP (was part of S2).** A real GUI via `nih_plug_egui` rather than the host's
generic parameter list: three columns by signal flow, every one of the 30 parameters
wired, `ParamSlider` throughout so host gesture reporting and automation work, resizable
window with the size saved alongside the parameters. Density and Decay placed adjacent to
make their independence visible. Compiles clean and bundles; not yet visually confirmed in
a host.

**Input focus (was R1).** The input vector is now a control rather than a hardcoded
all-ones vector, which is what the ring topology needed to produce a circulating delay.
Measured on 4 lines at 23.0 / 40.6 / 71.9 / 127.1 ms: at focus 0 the taps interleave the
bare line delays with the circulating ones, and at focus 1 only the cumulative sums
survive — 23.0, 63.6, 135.5, 262.6 ms, then a second lap at 285.6, 326.2 and 398.1, the
pattern repeating once per 262.6 ms lap. Energy-preserving across the sweep and bit-exact
at zero. A test asserts the decay rate does not move with it.

Variable-N FDN, 1–16 lines, per-line allpass diffusion inside the loop, continuous
per-line pan. The orthogonal mixer with its scatter axis and ping-pong topology. The
density spine, measured monotonic and decay-neutral. Nine notated regions with a
falsifiability check. In-loop bass multiply and a post Butterworth filter pair. Stereo
delay with cross-feed, offsets, and flange-capable modulation. Echo density, T60-per-band,
mixing time and denormal measurement. Sample-rate correctness across 44.1–192 kHz. VST3
and CLAP bundles.
