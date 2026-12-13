# Backlog

Everything outstanding, in one place. `docs/adr/` holds the reasoning behind what is
already built; this holds what is not built yet. An item is **Ready** only if the design
question behind it is settled and the measurement to validate it already exists.

Status: 59 plugin parameters, 186 tests, zero warnings including clippy across
`--all-targets`, a working editor, VST3 and CLAP bundles building, verified across
44.1–192 kHz.

---

## Ready to build

Two axes, deliberately kept apart. The **section** says how settled an item is: ready here,
answered in Design notes, deferred in Stretch goals. The **epic** says what kind of work it
is, and splits this list three ways — the editor, new modules, algorithmic enhancements and
checks. Within each epic the old rule still holds: nothing comes before what blocks it, and
otherwise smallest scope first, with blocking relationships stated in the item.

Three classes cover nearly everything, and the two exceptions are worth naming rather than
forcing. Performance has its own section because a speed-up is not an enhancement to what
the thing does. And a handful of items genuinely straddle two epics; each is filed under the
one that owns most of its work, with the other half called out where it sits.

### Epic: the editor

Everything whose deliverable is something the user looks at. One blocking pair lives
entirely inside this epic — R39 before R40 — which is the ordering rule still doing its
job; R48 before R49 was the other, and closing R48 turned up two faults that are now
fixed: the region map was being drawn off the bottom of the window, and the labels lost
against the ground. Finding those is what the render was built for. The one dependency
that reaches in from outside is R21, and it now reaches further — R57, R40 and R69 all
grow when those feed controls land, so none is finished until they have.

Every item here can now be checked with `cargo xtask render`, which writes a picture of
the editor to `target/render/editor.png` without a host (R48).

**R69. Four module columns, in signal order, with the feeds that make the order real.**
The layout is organised by what a control *is* — every slider in one column, every
modulation source in another — and the sketch reorganises it by what the signal passes
through: a header strip, then INPUT (with OUTPUT beneath it: mix, volume, gate), TREM
(plus bloom), DELAY (plus micropitch), and REVERB (with the 2D macro space in it). Four
columns of 1672, which the window now is.

Dogfooding arrived at the same arrangement independently, and fills in what the modules
hold at each end: input gate, dynamics and bloom going in; output gate, dynamics and
ducking coming out. That pairs the existing Gate with R47's ducking and R26's bloom, and
it answers half of "where does Gate go" below — there is one at each end, which the
`Position` control already allows for.

This is two tickets that only make sense together, which is why it is one. The columns
are a rearrangement of controls that already exist, and R21's controllable feeds are what
make the arrangement truthful: a column reading left to right says "input, then trem,
then delay, then reverb" and the feeds are what let it actually be that, or a dry feed
straight from input, or both at once. Reading the layout as a signal path while the
routing is fixed would be a diagram that lies.

Three things are not yet settled and should be before this starts:

* **TREM does not exist, and the ticket for it is a stretch goal.** S5 is the tremolo,
  parked as "eventually". A column named for a module that is not on the ready list is
  the sequencing problem to settle before anything starts: either S5 is promoted and R69
  waits for it, or the column goes in with what already modulates and TREM arrives later.
  There is no tremolo in the chain today; `character.rs` has flavours
  and the modulation section has depths and rates, but nothing amplitude-modulates. A new
  module is `reverb-core` work and belongs to that epic — this ticket should not quietly
  grow one. Decide whether TREM is a new block or a renaming of what `character.rs`
  already does, and read ADR-0029 before answering, because "one structure where one
  structure will do" applies.
* **Where the current sections go.** Nine sections map onto four columns unevenly:
  Structure and Gate are not obviously INPUT, TREM, DELAY or REVERB, and the sketch puts
  gate under OUTPUT. Modulation is a source for several modules at once, which is the
  reason it is its own column today. A section that does not fit the signal order is the
  thing to resolve first, not last.
* **The 2D macro space, and which two axes it shows.** `Coord` has three — density, size
  and brightness — and the region map draws size against brightness. Dogfooding asks for
  a picker on density against size, which is the same space seen from a different side
  rather than a new thing, so the question is whether the map gains a choice of
  projection, is replaced by the density/size pair, or whether both are drawn. Whichever
  it is, the landmarks come from `REGIONS` and `--regions` already checks they stay
  distinct. The sketch puts it inside REVERB rather than across the bottom, where it is
  now pinned; density is not a reverb-only control, so that placement is part of the
  question. S6 and R55 are nearby.

Blocked on R21. The shadow panels are the piece of this that is already built: every
section is a panel, `PANEL_WIDTH` sizes them, and four columns at the present width need
1576 of 1672, so the width is there without redesigning the rows.

**R45. Gate gain-reduction meter.** The first meter in the plugin: nothing currently
carries a value from the audio thread to the editor, so this needs that path as well as
the widget — an atomic the gate writes and the editor reads, sized and named so the next
meter reuses it rather than inventing a second one.

**R49. Light and dark finishes.** The grounds are in: `crates/reverb-plugin/res` holds
both at 1672x941, the editor opens at that size and picks between them from egui's
light/dark flag. What is left is everything in front of them — the current blue was
chosen against a flat fill, the dark ground wants its green accent, and R68 says the
labels lose against the sputter. R67 belongs with this: the fix changes how the column
rules are drawn, which is a decision about the finish.

**R57. Make controls that cannot apply look like it.** Several controls are silently
inert depending on another: Time L and Time R do nothing while Delay Sync is on, the
right-hand side's controls do nothing in the mono modes (R56), Ring Separation does
nothing at one ring, and Crossfeed is forced off in Dual Mono. R21 adds two more: with
Input -> Delay at zero the whole early column is inert, and Delay -> Reverb along with it.
Today they all look live and respond to the mouse. Decolour and disable them instead, or
hide them — pick one and apply it everywhere, because two conventions for "not now" is
worse than either. The editor's five row primitives would each need a disabled state,
which is where the work is.

**R39. A knob primitive.** Blocks R40. Clearspace, ticks, a pointer and labels, as a
sixth primitive beside `row`, `toggle`, `choice`, `dropdown` and `monitor_row`. All five
of those are full-width rows, which is why every control currently has the same visual
weight whatever its importance.

Dogfooding points at `egui_knob` rather than writing one. Worth looking at first, but the
bar is the five primitives already here: a knob that cannot take a `ParamSlider`'s
gestures - begin, set, end, double-click to reset, shift-drag to fine-adjust, click the
value to type one - is a downgrade whatever it looks like, and those are what
`every_parameter_reaches_the_host` and the R14 hover text are built on.

**R40. Visual priority, and what actually deserves it.** Needs R39. Density, Character and
Tone are the controls the design is built around, and each sits in its section looking
exactly like the parameters it subsumes.

Dogfooding puts something **above** them, which is worth taking seriously because it comes
from using the thing: Delay Level, Late Level and Send are what tell you what is actually
happening, and all three currently look like every other row. The ranking it asks for is
levels and send first, then the three macros, then the ordinary parameters. R21 makes the
cluster five: the two input feeds join it, and they are the controls that say whether the
halves are in series or parallel, which is the first thing a reader of the panel wants.
That is a different layout from "make the macros big", and the levels are the cheaper
half — they need weight and placement rather than a new primitive, so they do not have to
wait for R39.

### Epic: new modules

A block that does not exist yet, whether it sits in the chain (a limiter, a width control,
a second gate), reads the input to drive something else (ducking, bloom), or is a network
beside `Fdn` rather than inside it (the figure-eight). Nothing here blocks anything else,
which is what makes this the epic to pull from when the other two are stuck on a design
question. R62 is the odd one: a third time source is a module-shaped change whose trigger
is an editor control, so its work splits across this epic and the one above.

**R59. A post brickwall limiter.** Nothing bounds the output today: Output Gain is a plain
multiply, feedback up with Character driving a saturator can push the wet well past unity,
and Freeze bypasses the loop's losses on purpose. A limiter at the very end of the chain,
after the mix, is the cheap insurance. Design question to settle first, and it is the usual
one here: a brickwall that engages only above a threshold is a safety device, while one
that is always in circuit is a sound, and those want different defaults. The `Envelope`
from R18 is the follower; what is new is the gain-computer shape and a lookahead buffer, if
it gets one.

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

**R26. Bloom: an envelope follower on the input driving feedback or pre-delay.** A
swelling attack rather than an immediate one. R18 built and shared the `Envelope` this
needs, so the follower is done and the question is what it should drive.

**R27. A Dattorro figure-eight architecture.** Not a third `Topology`: that enum selects
the mixing matrix within an FDN, and the figure-eight is a different network shape — two
cross-coupled allpass loops with specific pickup taps rather than an N×N matrix over N
delay lines. It belongs beside `Fdn` as a sibling, sharing the blocks but not the
structure. The largest item on this list and the one most likely to pay for itself,
since it is the topology behind most plate and hall algorithms worth copying.
### Epic: algorithmic enhancements and checks

The DSP itself, plus the tools that judge it — they belong together because a claim about
decay or density is worth exactly as much as the measurement behind it, and several items
here are nothing but a measurement that needs averaging. R53 blocks the measuring half of
R55 and sits ahead of it. Two items straddle: R22's ring-control confusion is an editor
problem wearing an algorithmic hat, and R21 is signal routing rather than a new algorithm,
kept here because what it changes is the shape of the chain.

**R64. `--regions` reports distinctness from a single capture.** The tool prints "all 9
regions are measurably distinct", and that line is one draw of a lottery. Across four
sample rates, which is four independent mode layouts, the shipped settings collide at
88.2 kHz (Room with Chamber) and are clean at the other three; a change elsewhere moved
which pair collided without making collisions more likely. Mixing time is the culprit: at
equal decay Plate and Hall read 67/107, 132/132, 92/87 and 82/112 ms across those layouts,
so the gap closes to nothing and the order reverses. This is the same lesson as ADR-0012
and ADR-0027, in the one metric here that has not learned it: `ringing` averages over five
sizes and prints a scatter, and this should too, flagging a pair only when it collides in
most layouts rather than in one. Ready: the measurement exists, `SIZE_SPREAD` in
`ringing.rs` is the pattern to copy, and until it is done the distinctness line should not
be quoted as a result. The README and the engineering log already say so.

**R65. Does the modulation ramp start too late?** `DensitySpine::mod_depth` ramps from
density 0.55, so mid densities get almost none, and the room point (density 0.68) measured
39.1 +/- 4.2 % peakiness against an ideally diffuse reference's 29.6 — the worst of the
four points measured and beyond its own scatter. Raising the ceiling to 0.7 ms did not
address this, because the ramp's *start* is what starves the middle. The hypothesis is
that moving the start earlier fixes the room point without touching the ends. Not ready
for one reason: `ringing` measures at a single density (0.97), so the thing to build first
is a density sweep of peakiness, averaged over mode layouts, which would say whether the
middle is genuinely worse or merely unmeasured. Noted when R54 was closed.

**R66. Eight input diffusers, for the middle of the density range.** R24 asked whether 8
buys anything over 4 and the answer is yes, but only in one place. Measured by rebuilding,
early echo density meaned over five mode layouts: at density 0.60 four stages read
0.325 +/- 0.041 and eight stages of the *same* 30.4 ms total read 0.458 +/- 0.027, which is
several times the scatter. Doubling the total length as well reads 0.527 +/- 0.047, so most
of the gain is the staging rather than the smear. At density 0.30 the figures are identical
to three decimals, because the spine has the chain bypassed there, and at density 1.00 they
are noise-dominated (+/- 0.112) and not monotonic, so no benefit is demonstrable at the top.
Cost is +6 % ns/sample at 16 lines, agreed by two interleaved pairs; between-run drift on
this machine is larger than that, which is why it was measured paired.

So the shape is the one R24 guessed: the count wants to be on the density macro, high in
the middle and nowhere near the clean end. Not ready, for two reasons. The chain is a
fixed-size array, so a variable count means running the extra stages bypassed rather than
not running them, and whether that is a count at all or simply a second smear ramp is the
design question to settle first — see ADR-0029 on what is allowed to be a mode. And it
moves early density where Ambience, Room and Chamber live, so adopting it means re-checking
the landmarks and a round of play-testing, not just a constant. The four extra millisecond
values used for the measurement were picked to be distinct and non-harmonic, not tuned.

**R34. A steeper bass shelf?** (was D3.) A first-order shelf at 400 Hz delivers 1.82x of a
requested 2.0x at 125 Hz. Correct behaviour for the filter, but it means the control never
quite does what it says well below the crossover. Investigation: decide whether the
gradient is limiting in practice, and offer a steeper shelf only if it is.

**R19. The density macro zippers.** Audible stepping when the control moves. It drives
six settings at once and several of them are not smoothed, so this is probably a missing
smoother rather than a block-rate problem. Needs identifying per target rather than
smoothing everything by reflex.

**R61. Let in-loop damping go below the throb floor, behind an experimental flag.**
ADR-0006 floors loop damping at 7 kHz because below it the tail throbs — measured at 17.9 %
against 8.0 % with the loop open — and that decision stands for the shipped control.
Dogfooding asks to hear it anyway, which is fair: the throb is a *sound*, it is what some
old digital boxes do, and the measurement says how much of it you get rather than that it
is unusable. Small change: the floor is a constant in `tone`, so this is a toggle that
lowers it plus a label that says what it costs. Keep it out of the macro's range, so the
default journey is unchanged.

**R60. Let feedback reach unity behind a safety toggle.** `SAFE_FEEDBACK` caps the delay's
feedback at 0.995 because a linear loop at unity never decays and above it diverges.
Dogfooding wants the runaway available deliberately — self-oscillation is an instrument,
and the character saturator already bounds it in practice when it is in the loop. So the
toggle is only honest if it is paired with something that limits: either R59's limiter or a
requirement that Character's drive is engaged. Decide which, because "allow oscillation"
with nothing downstream is a way to send a DAW's master bus to full scale.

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

**R21. Controllable feeds, so parallel and series are positions rather than a mode.** Was
"should density cross-balance the two levels and the send?", which is struck: making the
headline knob a mix control was always the risky half of it, and this is the version that
gets the same reach without putting loudness on a macro. R69 now depends on this: a layout
read left to right as a signal path is only honest if the path is the one the feeds make.

Three feeds decide what each half hears. Two of them are currently hardcoded to unity:

| feed | today | wanted |
| --- | --- | --- |
| Input -> Delay | `din = fed`, implicit 1.0 | a level |
| Input -> Reverb | `predelay.write(fed + ...)`, implicit 1.0 | a level |
| Delay -> Reverb | `delay_send`, exists | unchanged |

That is the whole change, and the useful part is what the third column buys. With Input ->
Reverb at zero and Delay -> Reverb up, the tail hears only the repeats: the two halves are
in **series**, which the plugin cannot do today at any setting, because the late network is
fed the dry signal whatever the send is set to — the premise D9 established and R21 used to
have backwards. Both input feeds up and the send at zero is **parallel**, which is what
ships now. All three up is both at once, and Input -> Delay at zero with Input -> Reverb up
is the reverb alone, reachable today only by pulling an output level.

So series, parallel and the blend between them become positions on continuous controls
rather than a routing enum, which is the test ADR-0029 sets for anything wanting to be a
mode: there is no structural obstruction here, just two numbers that were never exposed.
Nothing is duplicated and no second signal path appears — the controls sit where the code
already sums.

Settled, so that it is not re-argued:

* **The feeds take `fed`, not `dry`**, so the gate still applies to both halves when it is
  set Into Effects.
* **There is no Reverb -> Delay feed**, and that is deliberate rather than an omission.
  It closes a loop around both machines, and nothing calibrates the gain of a loop that
  large: `SAFE_FEEDBACK` caps the delay's own feedback for exactly this reason, and R60 is
  the ticket for relaxing even that behind a guard. A fourth feed would need its own
  stability story before it needed a knob.
* **These are input feeds; Delay Level and Late Level stay output levels.** Five controls
  then decide what you hear, plus the mutes and solos, which act on the output side only.
* Smoothed per sample at `GAIN_SMOOTH_MS`, as the levels and the send already are.

What it does *not* do: R55's complaint is that the FDN never becomes the delay the user
means, and series routing does not change that, because the musical delay controls still
live in `StereoDelay`. R55's first direction ("let density reach across the two halves")
is a different answer and is no longer this ticket. Related: R40 is the UI half and its
priority cluster grows from three controls to five; R57 gains two entries, since Delay ->
Reverb cannot do anything with Input -> Delay at zero. R53 still blocks measuring any of
it through the assembled chain, so validation is a parameter-level test that each feed
reaches the sum it claims to, plus listening.

**R20. Does channel mode break the ring handoff?** Open question: with one ring, does the
stereo input start two lines at once rather than letting the circuit hand off from a
single entry point? Ruled out as the cause of the pan skew — left-only input measured
identically to both channels — but that only settles the balance, not whether the
circulation feels right.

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

* **Let density reach across the two halves.** The cheapest: cross-balance the levels and
  the send so the bottom of the travel *is* the front delay and the top *is* the tail.
  This was R21, which has since been rewritten as controllable feeds — those make series
  routing possible but leave this question open, because a feed the user sets is not the
  macro reaching across. Honest risk, unchanged: it makes the headline knob a mix control,
  and the project has so far kept loudness off the macros.
* **Give the FDN the delay's controls** at low density, so one tap at density 0 is a real
  delay with a real delay's controls and `StereoDelay` becomes a pre-delay again. This is
  the version that matches ADR-0028 and it is now **S6**, a stretch goal: it was the
  original vision for the plugin, and against what has actually been built it is a large
  piece of work standing between here and a complete V1.
* **Accept two machines and say so**, renaming the halves Early and Late (done) and
  dropping the continuum claim from the front page. The cheapest and the least interesting,
  and it should not be chosen by default just by nothing else being chosen — though with
  S6 deferred and R21 making the two machines properly routable, this is the position the
  plugin is actually in, and the front page should not claim otherwise in the meantime.

R53 blocks measuring any of it: nothing can currently capture the assembled chain, so
"does density bridge the gap" cannot be answered with a number today, only by ear.


---

## Design notes

Answered questions and accepted limitations, kept because they were asked. The numbered
ones carry an epic like anything else, and it is mostly one epic: D5, D8, D9 and D10 are all
editor questions, D7 is a module that would only exist if reverb modulation ever grows past
a single depth. Being here rather than above means the question is settled, not that the
work is done. D5 is settled as *no* — the macro direction makes per-line editing the wrong
default — so the reason is here to stop the idea coming back unexamined. D8 is settled as
*not yet*, with the polar-decomposition trick worked out so whoever wants it does not have
to re-derive it.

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
  this that surprised R21: the pre-delay is written `fed + delay_out * send`. R21 is now
  the ticket that acts on it, by putting a level on that `fed` so the two halves can run
  in series.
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

**P2. Is the AVX-512 variant worth shipping at all?** `cargo xtask bundle-variants`
builds two, `x86-64-v3` and `x86-64-v4`, and nothing has ever measured the difference
between them. Two bundles is two things to name, ship, document and support, and the
honest default would be one unless the second earns its place.

The measurement exists: build `matvec` and the plugin at each level and compare. P1 says
per-line work is about 80 % of the cost and the matrix 36 ns of 316, so the ceiling on
what wider vectors can do here is visible before starting — and the current code is
scalar per line, so the compiler is auto-vectorising or not on its own, which is the
first thing to check rather than assume.

Two things make this more than a micro-optimisation question. ADR-0025 is the record of a
`target-cpu=native` build crashing a Comet Lake machine on `vcvtusi2ss`, so instruction
sets here are a correctness story as well as a speed one. And AVX-512 downclocking is
real on some parts, which means a v4 build can measure *slower* in a long callback than
the v3 one — a null result worth having either way. If v4 does not pay, drop it and
ADR-0025 gains a second record saying so.

---

## Stretch goals

S2 (editor) and S3 (micropitch) have both been cleared: micropitch is built, and the
editor is no longer a goal with an end — it is continuous improvement from here, so its
remaining work lives in the ordinary list above rather than as a stretch item.

By epic: S6 is algorithmic and is the one that would change what the plugin *is*; S1, S4
and S5 are all new modules. Nothing here is an editor item, which is the shape you would
expect — a stretch goal is a thing the plugin cannot do, and the editor can already be
improved a row at a time.

**S6. One structure after all: give the FDN the delay's own controls.** The original
vision, and the one ADR-0028 describes: the FDN at density 0 is a bank of independent
delay lines, so it should *be* the delay, with tempo-synced line times, an offset between
the sides, cross-feed and the flavoured character — and `StereoDelay` in front demoted to
the pre-delay it started as. Density would then walk one machine from a delay to a wash,
which is the claim the project was built on.

It is here rather than in the ready list because of what building the rest revealed. The
musical delay identity is not one control but a cluster: `delay_sync`, two divisions, two
times, two offsets, link, two feedbacks, feedback link, cross-feed, damping, character,
flavour and in-loop placement. Reaching them from the FDN means either moving that cluster
onto the network — which must then hold them per line, where today they are per side — or
teaching the spine to write them, which is the tier-2 list in ADR-0030 growing by a dozen
entries. Either way it is a rebuild of the front half of the signal chain, with every
preset, landmark and measurement re-tuned behind it, and R53 means the result cannot be
measured end to end until that is fixed too.

So the honest position is that it is a long way from here to there, and a complete V1 does
not need it: R21's controllable feeds give series and parallel routing, the halves are
named Early and Late, and the FDN's own continuum is real and measured even if the front
delay is the one with the musical controls. What this costs is the claim, not the plugin.
See R55 for the two cheaper directions and which of them the front page should reflect
while this is deferred.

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

**S5. Tremolo into reverb.** R69 wants this promoted: the sketched layout gives tremolo a
column of its own between input and delay, which is a stronger claim than "eventually" and
is the thing to decide before that layout starts. Raw input modulation ahead of the effect
— amplitude, not the delay-time modulation that already exists — so a single line at full
mix with character becomes a tremolo'd slap or a pulsing wash. It is a new block rather
than a setting, which is what keeps it a stretch: an LFO on the input gain, which is the
one place in the chain nothing modulates today. Cheap to build and easy to get wrong,
because tremolo ahead of a long tail pumps the tail's input rather than the tail, and
whether that is the wanted sound is unknown until someone hears it. `Lfo` already has the
shapes and the ramped block-edge evaluation it would need.

**S4. Shimmer: an octave shifter in the feedback path** (was R25). Moved here from the
ready list: wanted eventually, but not a priority, and a natural follow-on from S1 rather
than from the micropitch block. An octave splices every 50 ms against 9.6 s at nine cents
— about 190 times more often — so the splice artefact micropitch gets to ignore becomes
the entire problem. Needs a real pitch shifter, not a detuner with a bigger number.

---

Completed work is not tracked here. The code is the record of what was built, `git log` of
when, and `docs/adr/` of why — including the measurements and retracted claims that the
code itself cannot show.
