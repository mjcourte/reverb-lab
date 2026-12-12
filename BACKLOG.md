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

**R48. A skeleton for visual assets, fonts, and a static render in the build output.**
Blocks R49, and worth doing before the rest of the UI work rather than after. Nothing in
this project renders a glyph, so every layout change so far has been verified by
arithmetic and by eye in a host — and the tofu-box bug in ADR-0021 is what that costs. A
render of the editor as a build artefact makes every UI ticket checkable without loading
a plugin.

**R35. A public-facing README, and retire GOALS.md.** Blocks R36 and R37. The README is an
engineering log and reads like one. Split it: a front page saying what the plugin is and
how to play it, with the measurements, retractions and derivations moved behind it. The
technical material stays — it is the project's method — but it stops being the first thing
a reader meets.

`GOALS.md` should come out of this pass obsolete. It is 1406 lines, and most of its
decisions now have an ADR: "Three matrices, not one" is ADR-0001, the spine and the
parameter-count problem are ADR-0005, the warning about character inside the loop is
ADR-0007, spring is S1. What still lives only there is the delay-reverb continuum analysis
and its three regimes, the "small source bank, not per-line oscillators" modulation design
(which R23 should read before it starts), and the section on where the continuum is
deliberately left. Those want homes — an ADR or the README's technical half — before the
file goes. Three places point at it and need repointing: `mixer.rs`, `stereo_delay.rs` and
the README itself.

The README's "The editor" section is stale in ways R42 noticed while renaming two
headings there and left alone: it says "All 31" parameters where there are 55, "Every
control is a `ParamSlider`" where there are now four row primitives, and it still lists
Late as carrying damping, bass multiply and crossover, which the tone macro replaced. The
"Plugin" section also claimed there was no custom editor, flatly contradicting "The
editor" two screens later; that one is fixed, since ADR-0025 rewrote the section anyway.

**R36. README diagrams for the three continuum macros.** Needs R35. One diagram each for
density, character and tone, showing what moves underneath as the control sweeps. The
density staging diagram in `density.rs` is the model, and `--density-sweep` already prints
the numbers to draw it from.

**R37. README diagrams for the mix topology modes.** Needs R35. Scatter, ping-pong and
rings as pictures rather than as a paragraph about determinants.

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

**R20. Does channel mode break the ring handoff?** Open question: with one ring, does the
stereo input start two lines at once rather than letting the circuit hand off from a
single entry point? Ruled out as the cause of the pan skew — left-only input measured
identically to both channels — but that only settles the balance, not whether the
circulation feels right.

**R21. Should density drive the delay-to-late send?** In pure delay mode with the send at
zero, density changes nothing audible, which makes the headline control look broken.
Either the macro should open the send, or the interaction needs to be visible in the UI.

**R39. A knob primitive.** Blocks R40. Clearspace, ticks, a pointer and labels, as a
fifth primitive beside `row`, `toggle`, `choice` and `dropdown`. The editor's four
primitives are all full-width rows, which is why every control currently has the same
visual weight whatever its importance.

**R40. Macro controls get visual priority.** Needs R39. Density, Character and Tone are
the controls the design is built around, and each sits in its section looking exactly like
the parameters it subsumes. Give them the weight their role has.

**R22. Rings of two skew under input focus.** Four rings over eight lines gives two
members each, and a ring of two has two positions, opposite each other. One holds line 0,
input focus sends everything there, and the image leans that way — +0.22 right-heavy, the
one case the pan rework did not improve. No pan pattern fixes it. The options are
spreading input focus across the ring entry points, or dropping rings of two in favour of
ping-pong, which is what they already are. The second is half of what R11 originally
proposed and is still open.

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

Detailed in [GOALS.md](GOALS.md). S2 (editor) and S3 (micropitch) have both been cleared:
micropitch is built, and the editor is no longer a goal with an end — it is continuous
improvement from here, so its remaining work lives in the ordinary list above rather than
as a stretch item.

**S1. Spring reverb.** Least likely, and its section explains why: every delay line here
has constant group delay, and a spring is defined by dispersion. Reachable only as a far
corner — one line, ~50–100 graded allpasses. M1 and M2 are now built and validated, so
the tools it needed are waiting; the work itself is not started.

**S4. Shimmer: an octave shifter in the feedback path** (was R25). Moved here from the
ready list: wanted eventually, but not a priority, and a natural follow-on from S1 rather
than from the micropitch block. An octave splices every 50 ms against 9.6 s at nine cents
— about 190 times more often — so the splice artefact micropitch gets to ignore becomes
the entire problem. Needs a real pitch shifter, not a detuner with a bigger number.

---

Completed work is not tracked here. The code is the record of what was built, `git log` of
when, and `docs/adr/` of why — including the measurements and retracted claims that the
code itself cannot show.
