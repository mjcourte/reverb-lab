# Backlog

Everything outstanding, in one place. `docs/adr/` holds the reasoning behind what is
already built; this holds what is not built yet. An item is **Ready** only if the design
question behind it is settled and the measurement to validate it already exists.

Status: 55 plugin parameters, 175 tests, zero warnings, a working editor, VST3 and CLAP
bundles building, verified across 44.1–192 kHz.

---

## Ready to build

Ordered so nothing comes before what blocks it, and otherwise smallest scope first.
Blocking relationships are stated in the item.

**R54. Modulation depth: 0.5 ms leaves peakiness on the table.** `MAX_MOD_DEPTH_MS`
is 0.5 ms, giving 3.8 cents of peak pitch deviation. Averaged over mode layouts, the
shipped setting reads 32.0 +/- 3.9 % late-band peakiness; at 0.7 ms it reads 28.0 +/- 1.1
at a cost of 5.3 cents. The constant's own docs argue vibrato does not begin until well
past 11 cents, so 5.3 is inside the budget that reasoning allows.

The scatter is the more interesting half. Unmodulated the figure is 46.1 +/- 13.7: how
smooth the tail is depends on where the modes happen to fall. Depth collapses that to
+/- 1.1, so the tail stops being a lottery. ADR-0027.

A hypothesis the same measurement raises, not yet tested: the depth ramp starts at
density 0.55, so mid densities get almost none. The room point (density 0.68, spine depth
0.144 ms) reads 39.1 +/- 4.2 against an ideal reference's 29.6, the worst of the four
points measured and beyond its own scatter. If depth is the cause there too, the ramp's
start is the thing to move, not the ceiling.

Whether 5.3 cents is acceptable is a judgement about audible character, which is why this
is a ticket and not a commit: the figures say it is safe by the project's own stated
threshold, and nobody has heard it.

**R24. Input diffuser count, and a collision guard for the delays.** Four
allpasses, at the bottom of the 4-to-8 range the literature suggests, and R16 showed the
per-line chain gained a lot from going to four. Whether 8 buys anything is unmeasured.
`INPUT_DIFFUSERS` is a compile-time constant, so sweeping means rebuilding, as the
`diffusers` bin already does for the per-line count. Going to 8 roughly doubles the
chain's ~30 ms, which is an argument for putting the count on the density macro: most
smearing where the density wants it, none at the clean end.

This ticket used to claim the delays were "not mutually prime in samples — 228, 172, 611,
446 at 48 kHz, three of them even". That is the raw millisecond conversion, not what runs:
`prepare` wraps it in `nearest_prime`, so the delays in use at 48 kHz are 229, 173, 613
and 449. Checked at 44.1, 48, 88.2, 96, 176.4 and 192 kHz — every rate comes out all-odd
and distinct. There is no shared factor of two to remove.

What is missing is the collision guard. `redistribute` has one for the line delays: take
`nearest_prime(target)`, and while it collides with one already chosen, walk to
`next_prime_above`. The input chain calls `nearest_prime` four times independently with no
such check, so at an arbitrary rate two diffusers can land on the same prime. Lift the
loop into a shared helper in `util` and give it a test that sweeps the standard rates and
a wide range of arbitrary ones, asserting the delays are distinct and mutually coprime.

**R34. A steeper bass shelf?** (was D3.) A first-order shelf at 400 Hz delivers 1.82x of a
requested 2.0x at 125 Hz. Correct behaviour for the filter, but it means the control never
quite does what it says well below the crossover. Investigation: decide whether the
gradient is limiting in practice, and offer a steeper shelf only if it is.

**R19. The density macro zippers.** Audible stepping when the control moves. It drives
six settings at once and several of them are not smoothed, so this is probably a missing
smoother rather than a block-rate problem. Needs identifying per target rather than
smoothing everything by reflex.

**R63. Clear the `needless_range_loop` warnings.** `cargo clippy --workspace` is not clean
even though `cargo build` is: seventeen lints in `reverb-core` and six across the measure
bins, almost all of them a loop variable used only to index one slice, plus one manual
`div_ceil`. None is a defect — they are all `for i in 0..n { a[i] }` where
`a.iter().enumerate()` reads better and bounds-checks once. Worth doing as one sweep so
that "zero warnings" means clippy too, and worth doing by hand rather than with
`--fix`: several of the loops index two slices at once, where `enumerate` plus `zip` is
either clearer or worse depending on the line, and the matvec hot paths should not change
shape without a look at what they compile to.

**R61. Let in-loop damping go below the throb floor, behind an experimental flag.**
ADR-0006 floors loop damping at 7 kHz because below it the tail throbs — measured at 17.9 %
against 8.0 % with the loop open — and that decision stands for the shipped control.
Dogfooding asks to hear it anyway, which is fair: the throb is a *sound*, it is what some
old digital boxes do, and the measurement says how much of it you get rather than that it
is unusable. Small change: the floor is a constant in `tone`, so this is a toggle that
lowers it plus a label that says what it costs. Keep it out of the macro's range, so the
default journey is unchanged.

**R59. A post brickwall limiter.** Nothing bounds the output today: Output Gain is a plain
multiply, feedback up with Character driving a saturator can push the wet well past unity,
and Freeze bypasses the loop's losses on purpose. A limiter at the very end of the chain,
after the mix, is the cheap insurance. Design question to settle first, and it is the usual
one here: a brickwall that engages only above a threshold is a safety device, while one
that is always in circuit is a sound, and those want different defaults. The `Envelope`
from R18 is the follower; what is new is the gain-computer shape and a lookahead buffer, if
it gets one.

**R60. Let feedback reach unity behind a safety toggle.** `SAFE_FEEDBACK` caps the delay's
feedback at 0.995 because a linear loop at unity never decays and above it diverges.
Dogfooding wants the runaway available deliberately — self-oscillation is an instrument,
and the character saturator already bounds it in practice when it is in the loop. So the
toggle is only honest if it is paired with something that limits: either R59's limiter or a
requirement that Character's drive is engaged. Decide which, because "allow oscillation"
with nothing downstream is a way to send a DAW's master bus to full scale.

**R48. A skeleton for visual assets, fonts, and a static render in the build output.**
Blocks R49, and worth doing before the rest of the UI work rather than after. Nothing in
this project renders a glyph, so every layout change so far has been verified by
arithmetic and by eye in a host — and the tofu-box bug in ADR-0021 is what that costs. A
render of the editor as a build artefact makes every UI ticket checkable without loading
a plugin.

**R45. Gate gain-reduction meter.** The first meter in the plugin: nothing currently
carries a value from the audio thread to the editor, so this needs that path as well as
the widget — an atomic the gate writes and the editor reads, sized and named so the next
meter reuses it rather than inventing a second one.

**R46. Pre *and* post gate, or neither.** `GatePosition` is one enum of Off / Into Effects
/ Wet Output, so the two positions are mutually exclusive and there is no reason they
should be. The design question to settle first: do the two share one set of six settings,
or does each get its own? Independent settings double the gate's parameter count from
seven to thirteen, which is the parameter-count problem this project keeps choosing
against — but one shared threshold across a dynamic feed and a tail chop is likely to suit
neither.

**R47. Ducking.** Dynamics again, and the case is the one dogfooding made: the larger
reverbs take over, so the wet wants to step back while the dry is playing and return when
it stops. The `Envelope` R18 built is the follower; what is new is the control set and
where it reads its key from.

**R38. Post mid/side width control** (was D4). Pan spread is the right imaging mechanism
for the reverb, but there is no width control over the combined wet path including the
delay. A post M/S trim is a global readout control, not per-line micromanagement, so it
fits the macro direction rather than cutting against it.

**R49. Light and dark finishes.** Needs R48. Light: a pearl-white metallic ground, keeping
the current blue, which already suits it. Dark: a sputtered near-black ground with a green
accent. Both are finishes rather than flat fills, so they want either a procedural
gradient or an asset, which is why R48 comes first.

**R56. Mono → Mono still sums two different delay times.** Reported as "setting 1 line and
mono → mono still seems to have two delays stacking", and it is real rather than confusion.
`MonoToMono` sums the input and collapses the output at the very end, deliberately, so the
wet path can develop its field first — but the stereo delay in between keeps running two
sides with independent Time L and Time R, and `Lines (Max) = 1` applies to the FDN, not to
the delay. Collapsing at the end therefore sums two delays at different times, which is
exactly what was heard, and the Slapback preset has deliberately different L/R times, so it
is the clearest case.

Nothing is wrong in the DSP; what is wrong is that the mode promises mono and the controls
still offer a stereo image inside it. The fix is to decide what Mono → Mono means for the
delay — force `delay_link` on, or force the right side's time and offset to the left's —
and then make the controls it overrides inactive rather than silently ignored, which is
R57. Note that the mono presets were reported as sounding good, so whatever is chosen must
not change what they do: check each one before and after.

**R57. Make controls that cannot apply look like it.** Several controls are silently
inert depending on another: Time L and Time R do nothing while Delay Sync is on, the
right-hand side's controls do nothing in the mono modes (R56), Ring Separation does
nothing at one ring, and Crossfeed is forced off in Dual Mono. Today they all look live
and respond to the mouse. Decolour and disable them instead, or hide them — pick one and
apply it everywhere, because two conventions for "not now" is worse than either. The
editor's four row primitives would each need a disabled state, which is where the work is.

**R58. Mute and Solo for the early and late halves.** Asked for as a navigation aid rather
than a feature: the fastest way to hear what a control is doing to the tail is to silence
the delay, and the fastest way to tune the delay is to silence the tail. Both are reachable
today by dragging a level to zero and remembering where it was, which is exactly what a
solo button exists to avoid. Cheap in the DSP — a bool each, applied where the two levels
already are — and the question is only whether they are parameters a host can automate
(they should be, by the rule in `lib.rs` about every control being a `Param`) and what
solo means when both are soloed.

**R62. Tap tempo, as a third time source.** Dogfooding asks for host sync, tap tempo and
free time to be mutually exclusive modes, and notes "we also have `tap_lerp`, so we could
have an instance scoped tap tempo mode". `tap_lerp` is not related: it is `DelayLine`'s
linearly-interpolated read, one of three fractional taps beside `tap` and `tap_cubic`, and
the name means tapping the line rather than tapping a tempo. There is no tap tempo here.

The exclusivity half is already true: `delay_sync` is a bool, and when it is on the time
comes from the host's tempo and division and the time knobs are ignored — R57 is what makes
that visible. Adding tap tempo turns that bool into a three-way choice (Free / Sync / Tap)
and needs somewhere to put the taps, which for a plugin means either a parameter the host
can automate as a trigger or an editor button, plus a tapped-interval store that survives
`reset`. The division controls then apply to a tapped tempo as readily as to the host's,
which is the part that makes it worth having.

**R20. Does channel mode break the ring handoff?** Open question: with one ring, does the
stereo input start two lines at once rather than letting the circuit hand off from a
single entry point? Ruled out as the cause of the pan skew — left-only input measured
identically to both channels — but that only settles the balance, not whether the
circulation feels right.

**R21. Should density cross-balance the two levels and the send?** The ticket used to say
that "in pure delay mode with the send at zero, density changes nothing audible". The send
is not what does that. `process` writes `fed + delay_out * send` into the pre-delay, so the
late network is fed the **dry** signal whatever the send is set to; the send only adds a
share of the delay's output on top. Density is fully audible at send 0 as long as Late
Level is up. What silences it is **Late Level at zero**, which is a different control and a
reasonable thing for a user to have done — and then the headline control does look broken.

So the question is what density should do with the three controls that decide how much of
each half you hear: Delay Level, Send, Late Level. Dogfooding asks for a cross-balance —
early level falling as late level rises, with the send opening across the middle — which
would make the macro move the mix as well as the structure, and would mean the density
knob changes loudness. That is the thing to be careful about, and it is why this is still
a question. Related: R55 is the complaint that motivates it, and R40 is the UI half.

**R39. A knob primitive.** Blocks R40. Clearspace, ticks, a pointer and labels, as a
fifth primitive beside `row`, `toggle`, `choice` and `dropdown`. The editor's four
primitives are all full-width rows, which is why every control currently has the same
visual weight whatever its importance.

**R40. Visual priority, and what actually deserves it.** Needs R39. Density, Character and
Tone are the controls the design is built around, and each sits in its section looking
exactly like the parameters it subsumes.

Dogfooding puts something **above** them, which is worth taking seriously because it comes
from using the thing: Delay Level, Late Level and Send are what tell you what is actually
happening, and all three currently look like every other row. The ranking it asks for is
levels and send first, then the three macros, then the ordinary parameters. That is a
different layout from "make the macros big", and the levels are the cheaper half — they
need weight and placement rather than a new primitive, so they do not have to wait for
R39.

**R22. Rings of two skew under input focus, and the ring controls confuse.** Four rings
over eight lines gives two members each, and a ring of two has two positions, opposite
each other. One holds line 0, input focus sends everything there, and the image leans that
way — +0.22 right-heavy, the one case the pan rework did not improve. No pan pattern fixes
it. The options are spreading input focus across the ring entry points, or dropping rings
of two in favour of ping-pong, which is what they already are. The second is half of what
R11 originally proposed and is still open.

Dogfooding has now asked twice to remove every ring count except one, on the separate
ground that Mix Topology, Ring Amount, Ring Separation and Input Focus together are four
controls whose interaction nobody can predict from their names — and the rings measurement
says they are a *spatial* control, not a density one, so three of the four are buying
imaging that one ring plus Ring Separation already gives. Dropping the group count would
settle this ticket by deleting its subject. Decide that before chasing the skew.

**R26. Bloom: an envelope follower on the input driving feedback or pre-delay.** A
swelling attack rather than an immediate one. R18 built and shared the `Envelope` this
needs, so the follower is done and the question is what it should drive.

**R51. Decay runs long when the network is not mixed.** Measured in R32: with the spine's
diffusion, every octave band shortens by 14 % to 20 % as scatter goes from 0 to 1. At full
scatter the measured decay is close to the request — 2.07 s at 500 Hz for a 2.0 s ask —
and at the identity it reads 2.41 s, around 20 % long.

Not a measurement artefact: the fall is in every band and not only broadband, so it is not
the bend ADR-0023 warns about, and r-squared stays between 0.993 and 0.999, so it is not a
sparse tail defeating the fit. The per-line gains are calibrated per unit time from each
loop's own length with the diffusers included, so an isolated line should decay at the
requested time, and why the identity lands 20 % long is not yet explained. Worth finding
out before deciding whether to compensate: "Decay" not delivering the requested time at
low density is the user-visible half of it.

**R53. No preset can be measured through the path it describes.** The chain —
the stereo delay, pre-delay, the FDN, the post filters, micropitch, the gate and the
wet/dry mix — is assembled in `ReverbLab` in the plugin crate and driven by nice_plug
buffers. `reverb-core` holds every component and no assembly, and `reverb-measure`
depends on `reverb-core` alone. So nothing can measure what a preset does, which is how
two notes came to quote mixing times that reproduce under no method available (R52), and
why `no_preset_note_quotes_a_measurement` has to forbid the figures rather than check
them.

The fix is to move the assembly into `reverb-core`: an engine over plain slices with a
plain config struct, leaving the plugin as the parameter adapter it should be. `Preset`'s
eight enums are nice_plug derives, so they would have to split from their parameter
definitions to come along. A preset then becomes a config the measure crate can drive.

Worth more than the two figures: today only individual components can be measured, and
every finding about the instrument as a whole has been assembled by hand from pieces.

**R33. Cross-feed variants: random, and a variable number.** Random cross-feed, and
scatter with fewer or more cross-feeds rather than a single uniform rotation. R32
measured the baseline, so a variation now has something to beat — and a specific target,
since the uniform rotation turns out to peak near 0.7 rather than at 1.0 and to fall away
badly at low line counts (R50).

**R55. It is a delay and a reverb, not a continuum, and that is the headline complaint.**
Dogfooded verdict, worth recording in the words it was given: "we've created a delay +
reverb plugin, where the delay does special case delay stuff, and the reverb turned way
down in density sounds like some kind of a delay". Delay into reverb is a classic
combination and well trodden; ADR-0028's claim was something else, that one structure
spans both, and the plugin does not deliver that feeling even though the FDN genuinely
does span it.

The reason is structural rather than a tuning failure, and it is visible in the signal
flow: there are **two** delay machines. `StereoDelay` in front has the musical delay
controls — tempo sync, divisions, offsets, cross-feed, flavoured character, flange-capable
modulation — and the FDN behind it has the continuum. Walking density from 0 to 1 walks the
FDN from one tap to a wash, which is the continuum working, but it never becomes the delay
the user means, because that delay's identity lives in the box in front. So the continuum
runs parallel to the delay instead of through it.

Three directions, none costed yet, and the choice is a design decision rather than a task:

* **Let density reach across the two halves.** The cheapest, and R21 is exactly this
  question: cross-balance the levels and the send so the bottom of the travel *is* the
  front delay and the top *is* the tail. Honest risk: it makes the headline knob a mix
  control, and the project has so far kept loudness off the macros.
* **Give the FDN the delay's controls** at low density — tempo-synced line times, an
  offset, the flavoured character — so one tap at density 0 is a real delay with a real
  delay's controls, and `StereoDelay` becomes a pre-delay again. This is the version that
  matches ADR-0028 and is the largest of the three.
* **Accept two machines and say so**, renaming the halves Early and Late (done) and
  dropping the continuum claim from the front page. The cheapest and the least interesting,
  and it should not be chosen by default just by nothing else being chosen.

R53 blocks measuring any of it: nothing can currently capture the assembled chain, so
"does density bridge the gap" cannot be answered with a number today, only by ear.

**R27. A Dattorro figure-eight architecture.** Not a third `Topology`: that enum selects
the mixing matrix within an FDN, and the figure-eight is a different network shape — two
cross-coupled allpass loops with specific pickup taps rather than an N×N matrix over N
delay lines. It belongs beside `Fdn` as a sibling, sharing the blocks but not the
structure. The largest item on this list and the one most likely to pay for itself,
since it is the topology behind most plate and hall algorithms worth copying.

---

## Design notes

Answered questions and accepted limitations, kept because they were asked.

**Damping is a one-pole low-pass** (`OnePoleLp`), applied once per pass through each
line's feedback path, with a `LowShelf` beside it for the bass multiply. Not a high
shelf.

**D5. Per-line pan and per-line time are core-only.** There is an editor now, but sixteen
of anything still needs a canvas rather than a column of rows, and the macro direction
makes per-line editing the wrong default anyway.

**D7. A modulation source bank, if reverb modulation is ever more than one depth.** The
design that came out of the retired design document, kept because R23 proved the obvious
alternative worthless and this is what to reach for instead. Sixteen independent LFOs is
the wrong shape: what decorrelation needs is independent *phase*, not independent *rate*,
which is why `Lfo::value_offset` exists and why one oscillator read at sixteen phases is
what ships. ADR-0027 has the measurement that settles it. What a richer design would be is
two or three master sources — drift below 0.5 Hz, wow 0.5–6 Hz, flutter 6–30 Hz — with a
per-line phase offset generated from a spread control and a small source-by-target depth
matrix, where the targets are time, pan and filter cutoff. That is three rates, about nine
depths and one spread against sixteen oscillators, and it gives control over the
*character* of the movement rather than sixteen knobs that all do one thing. Modulating
pan is the best of the three and is free of stability risk because pan is in `c`
(ADR-0001); keep it sub-audio or the amplitude modulation generates sidebands.

**D8. A full matrix editor, if one is ever wanted.** Drawing an arbitrary `A` can be made
safe without giving up losslessness: take the polar decomposition `A = UP` and keep `U`,
which is the nearest orthogonal matrix to what was drawn in Frobenius norm. The user's
intent survives in that sense and the loop is stable whatever they draw. It belongs behind
a real editor and never on host sliders, which is ADR-0001's line and not a softening of
it.

**D9. What crosses from the early half to the late half, asked and answered.** Dogfooding
asked whether anything in the early column reaches the late one, and whether those controls
should therefore sit in a visually distinct "global" cluster. The answer from `process`:

* **Character reaches the tail, but only through the send.** It is applied to `self.delay`
  alone — nothing sets a character block on the `Fdn` — so degraded repeats feed the tail
  when Send is up, and at Send 0 the tail never hears it. It is an early control with a
  conditional path to the late half, not a global.
* **The late network is fed the dry signal regardless of the send**, which is the half of
  this that surprised R21: the pre-delay is written `fed + delay_out * send`.
* **Micropitch is not an early control at all.** It runs on the summed wet, after both
  halves and after the gate, ahead of the post filters so the detuned copy stays in the
  same band. "MP Mix plus Delay Level" interact only because Delay Level decides how much
  delay is in what micropitch widens.
* **Genuinely global**, in that they sit outside both halves: Mix, Output, Channel Mode,
  the two post filters, micropitch and the wet-output gate position.

So the UI question has a real answer: there is no early control that is secretly global.
There is a *post* cluster that is global and is currently scattered, which is the grouping
worth making. R40 is where that lands.

**D10. egui, and not iced.** Dogfooding suggests iced for a more powerful editor. The
survey that chose egui is in S2's history: of the three adapters, egui is immediate-mode
with trivial custom painting, vizia is the most polished route, and iced is declarative
with more verbose canvas work. This project's UI problem is not laying out rows neatly —
it is drawing things that are not sliders at all: the region map with a position marker,
sixteen lines as a time-against-pan scatter, a live EDC curve, the feedback matrix as a
heatmap. Those are custom painting over live state, which is where a declarative toolkit
costs the most and immediate mode costs the least. Staying on egui, and the answer would
only change if the editor turned out to need real widget composition rather than real
drawing.

Cleared in this round: **D1** was resolved when the modulation rate and depth were
exposed. **D2** (per-line pan clobbered by pan spread) is dropped — per-line pan is not
becoming a plugin parameter, so the override flag it wanted has nothing to serve.
**D3** became R34 and **D4** became R38. **D6** is settled: the per-band table is the
quotable figure and broadband is not a decay time, per ADR-0023.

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

S2 (editor) and S3 (micropitch) have both been cleared: micropitch is built, and the
editor is no longer a goal with an end — it is continuous improvement from here, so its
remaining work lives in the ordinary list above rather than as a stretch item.

**S1. Spring reverb.** Least likely of anything here, and the reason is the useful part.
A helical spring carries **dispersive** waves: group velocity depends strongly on
frequency, with a transition around 3–4 kHz, so an impulse arrives as a chirp — the
familiar boing — rather than as an impulse. Real tanks add several propagation modes with
their own dispersion curves coupled at the transducers, two or three springs of
deliberately different lengths, nonlinear clank at high drive, and **low** mode density,
which is why they sound wiry and metallic: the opposite of what the density macro drives
toward. Every delay line in this design has *constant* group delay — a delay plus a
damping filter delays all frequencies equally — so dispersion is a different operator and
no coefficient choice reaches it. The parameter that matters most for a spring has no
coordinate in this space at all, which is the clearest case of design stance 1 admitting
where it stops. Digital springs disappoint for the same reason: most approximate the chirp
with a short allpass cascade, getting its direction right and its steepness wrong, and
miss the multi-mode interference entirely.

It is still not a separate algorithm, because the building block is the per-line allpass
already here — the difference is quantity and grading. A reverb line is one delay plus one
to four allpasses at a shared coefficient; a spring is roughly *one* line with 50–100
allpasses whose coefficients follow a profile shaped to a target dispersion curve. So the
path is: make the cascade length a runtime value rather than `DIFFUSERS_PER_LINE`, give
the cascade a coefficient and delay profile over its index (the part needing real design
work, with the published dispersive-delay-line models as the reference), and validate
against the chirp — the pass/fail criterion is the instantaneous-frequency ridge having
the right slope and transition. M1 (group delay) and M2 (the ridge) are both built and
validated, so the tools are waiting; the work itself is not started. Clank stays a
separate structural toggle, like tape hysteresis (ADR-0029).

The honest risk: this may want so many sections per line that it is its own engine sharing
a primitive rather than a corner of the same space. That is an acceptable outcome, but it
should be discovered by measurement rather than assumed in either direction.

**S5. Tremolo into reverb.** Raw input modulation ahead of the effect — amplitude, not the
delay-time modulation that already exists — so a single line at full mix with character
becomes a tremolo'd slap or a pulsing wash. It is a new block rather than a setting, which
is what keeps it a stretch: an LFO on the input gain, which is the one place in the chain
nothing modulates today. Cheap to build and easy to get wrong, because tremolo ahead of a
long tail pumps the tail's input rather than the tail, and whether that is the wanted sound
is unknown until someone hears it. `Lfo` already has the shapes and the ramped block-edge
evaluation it would need.

**S4. Shimmer: an octave shifter in the feedback path** (was R25). Moved here from the
ready list: wanted eventually, but not a priority, and a natural follow-on from S1 rather
than from the micropitch block. An octave splices every 50 ms against 9.6 s at nine cents
— about 190 times more often — so the splice artefact micropitch gets to ignore becomes
the entire problem. Needs a real pitch shifter, not a detuner with a bigger number.

---

Completed work is not tracked here. The code is the record of what was built, `git log` of
when, and `docs/adr/` of why — including the measurements and retracted claims that the
code itself cannot show.
