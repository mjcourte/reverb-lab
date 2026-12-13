# Backlog

Everything outstanding, in one place. `docs/adr/` holds the reasoning behind what is
already built; this holds what is not built yet. An item is **Ready** only if the design
question behind it is settled and the measurement to validate it already exists.

Status: 66 plugin parameters, 216 tests, zero warnings including clippy across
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

Everything whose deliverable is something the user looks at. Both of this epic's blocking
pairs have now been worked through, and each turned up something the ticket did not
predict. R48 before R49 showed the region map being drawn off the bottom of the window
and the labels losing against the ground. R39 before R40 showed a bug that only the
rasterised output could reveal, which is the first of those here — the engineering log
has it. The ordering rule earned its keep twice.

What is left in this epic points one way, and it is no longer the columns. The editor is
knobs throughout (ADR-0035), the layout fits the window with a test that says so, and the
output chain sits in a band across the top. R69 is now blocked on a module that does not
exist rather than on a layout decision; R40's macro tier and R70's row of pills wait behind
it — the map itself is gone, which is the half of R70 that has landed.
R57 and R71 are the pair worth pulling next, because both are about the same handful of
controls that go inert and neither needs anything built first.

Every item here can now be checked with `cargo xtask render`, which writes a picture of
the editor to `target/render/editor.png` without a host (R48).

**R69. Signal order, and the module that is not built yet.** Four columns now exist and
the window holds them, which was half of this. What they are not is *in signal order*:
they read Early Reflections, Late Reflections, Structure and Gate, Modulation — organised
by what a control is, which is what this ticket set out to replace. The sketch reorganises
by what the signal passes through: INPUT, TREM, DELAY, REVERB, with the output chain in a
strip across the top.

The strip is built — Signal path, Tone (post) and Output sit above the columns, with
Channel Mode in the title row (ADR-0035) — and R21's feeds are what make a left-to-right
reading truthful rather than a diagram that lies. What is missing is TREM, which does not
exist: it is S5, a stretch goal, and a four-column signal order with a column for a
module that is not built is three columns and a gap.

So this splits. The arrangement is ready to do as soon as there is something to put in
the second column; until then, reordering the existing four buys a label change and
loses the grouping that makes Structure and Gate sit together. Do S5 first, or decide
the second column is something else.

Still open from the sketch and unchanged: whether the 2D macro space belongs inside the
reverb column, and which two of `Coord`'s three axes a picker there would show (R70).

**R70. Make Go to a row of pills.** The map is gone, along with the title's subtitle
sentence, and the room available to a column went from 530 points to 690 — which is what
unblocked R74. What is left of this ticket is the replacement: Go to is still a drop-down
hiding nine names behind a click, and a row of pills would show all nine at once and say
which one you are in, which is the only thing the map was really for.

That also answers R69's open question about which two of `Coord`'s three axes a picker
shows, by not having a picker. `--regions` is untouched either way: it is what earns a
landmark its name, and deleting the picture of the space did not touch the space.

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

**R57. Make controls that cannot apply look like it.** The convention is now decided for
one case and open for the rest. Where an inert control has a live counterpart to show in
the same place, the cell shows the live one: Time L/R and Div L/R now share a cell under
a caption that reads Time or Division, so Delay Sync changes what is on screen rather
than leaving two dead knobs on it (ADR-0035).

That answer does not generalise, because it needs something to swap to. These have
nothing: the right-hand side's controls do nothing in the mono modes (R56), Ring
Separation does nothing at one ring, Crossfeed is forced off in Dual Mono, and with
Input -> Delay at zero the whole early column is inert along with Delay -> Reverb. Today
they look live and respond to the mouse. Decolour and disable them, or hide them — pick
one and apply it to all four, because two conventions for "not now" is worse than either.

The work is a disabled state for `knob`, `toggle`, `toggle_pair`, `choice` and
`dropdown`. The knob is the interesting one: its end labels and its value readout both
stay meaningful while disabled, so greying the dial alone may be enough.

**R71. Feedback and ratio, rather than feedback and a dead knob.** Feedback Link makes
`fb_r` equal `fb_l` exactly, which leaves Feedback R inert — one of R57's cases, but with
a better answer available than hiding it. Linked, the pair could read Feedback and Ratio,
where the ratio scales the right side against the left and 1.0 is what Link does today.

Two things to settle before building it. It needs a new parameter, so the toggle stops
meaning "linked" and starts meaning "relative", which is a rename and a different control
rather than the same one behaving differently. And `SAFE_FEEDBACK` caps feedback for a
reason: a ratio above 1.0 can push the right side past the cap, so the clamp has to be on
the product and the knob's end labels have to tell the truth about where it stops.

Worth doing with R57 rather than before it, since both are about the same four controls.

**R40. The macro tier, once the columns stop moving.** The first half of this has landed:
the five controls that say what the plugin is doing — the two feeds, the two levels and
the send — are knobs in a Signal path cluster above the columns, with the two monitor
pairs beside them, and they were taken *out* of their sections rather than copied, so no
control sits in two places. The knob primitive is ADR-0034, and ADR-0035 took the rest
of the editor with it.

What remains is the tier below that: Density, Character and Tone are the controls the
design is built around and each still looks exactly like the parameters it subsumes.
Giving them weight means deciding where they sit, and R69 is about to rearrange every
column they sit in — doing it first is work R69 would throw away. So this waits on R69
rather than on the primitive.

D11 belongs here too: there is a *post* cluster (Mix, Output, Channel Mode, the two post
filters, micropitch, the gate position) that is genuinely global and currently scattered
across three sections. That grouping is the other thing this ticket owes.

### Epic: new modules

A block that does not exist yet, whether it sits in the chain (a limiter, a width control,
a second gate), reads the input to drive something else (ducking, bloom), or is a network
beside `Fdn` rather than inside it (the figure-eight). Nothing here blocks anything else,
which is what makes this the epic to pull from when the other two are stuck on a design
question. R62 is the odd one: a third time source is a module-shaped change whose trigger
is an editor control, so its work splits across this epic and the one above.

**R59. Lookahead for the output limiter, and the latency it would cost.** The limiter is
built and bounds the output exactly (ADR-0036); what it does not have is lookahead, so
its attack is instant and a sustained overload is distorted rather than ducked. That is
the right trade for insurance and the wrong one for anything that wants to be driven into
the limiter as a sound.

The open question is not how to write a lookahead buffer, it is what the latency costs.
This plugin reports none today, so adding a buffer means telling the host about a delay
that every setting pays for including the ones that never limit, or making the buffer
conditional and so making reported latency change while the host is running, which hosts
handle badly. A third option is to leave it: the ceiling is the only promise made, and it
is already kept.

Settle that before building anything. If lookahead goes in, the measurement is distortion
against drive at a fixed ceiling, which needs a bin that does not exist yet — the existing
tools measure decay and density, not harmonic content.

**R46. Pre *and* post gate, or neither.** `GatePosition` is one enum of Off / Into Effects
/ Wet Output, so the two positions are mutually exclusive and there is no reason they
should be. The design question to settle first: do the two share one set of six settings,
or does each get its own? Independent settings double the gate's parameter count from
seven to thirteen, which is the parameter-count problem this project keeps choosing
against — but one shared threshold across a dynamic feed and a tail chop is likely to suit
neither.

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
problem wearing an algorithmic hat, and R72 needs per-line setters that D5 has so far
kept out of the editor on purpose.

**R72. The PCM70's Circular Delays stop being circular after two repeats.** The preset is
a three-tap stereo delay — 292 ms panned right and damped 3 dB, 584 ms panned left, 888 ms
centre — and the part worth the ticket is the routing: the first two taps feed back into
the loop and the third does not.

R74's engine reaches the *layout* exactly. `--bin taps` puts the three arrivals at 292.0,
584.0 and 875.9 ms, at -3.00, -0.00 and -0.00 dB, panned right, left and centre. That was
captured at zero feedback, and at zero feedback it is a complete answer.

With the loop running it is not. Measured at feedback 0.5, the stereo balance of
successive arrivals reads +1.00, -0.48, -0.15, -0.15, -0.15, -0.15 — it pins after the
third arrival and never moves again. The repeats stop bouncing, which is the one property
the preset is named for. The cause is structural and follows directly from ADR-0039: a tap
is by definition not recirculated, so this engine feeds back the base tap alone, and the
recirculated signal is a fixed mixture that simply decays. The PCM70 sums its first two
taps into the feedback bus, so what goes round is itself re-panned on every pass.

Both land their arrivals on the same grid — multiples of the base time — so the difference
is not where the echoes are but how each one is weighted and panned. That is why the
zero-feedback capture looked like success and is also why it was not.

So what this ticket needs is a *second* recirculating tap, which is a different thing from
the taps R74 built and cannot be had by adding more of them. Options, none costed:

* A second feedback tap on the delay, at its own multiple of the base time. Small, and it
  is no longer a delay with one loop length — two taps into the feedback bus is a 2-tap
  MDFN on one line, which is R75's stability question arriving by the back door on the
  simplest possible case. That may make it the cheapest place to answer R75.
* Per-line time and gain on `Fdn`, which was this ticket's original plan. Still missing,
  still blocked on who may write per-line values (ADR-0030's tiers, D5).

The Plex comparison is still worth doing and is now a smaller question than it was: Plex
is "a discrete multi-tap cluster, countable echoes, not yet a wash" at density 0.22, and
the thing to find out is whether the network's own recirculation keeps the image moving
where the delay's does not.

**R73. Is a multi-voice chorus already a position on the density axis?** The SPX90's
Symphonic is a multi-voice chorus with two controls, rate and depth, and it is explicitly
not a reverb algorithm — it sits in the modulation family. That makes it an interesting
test of this project's central claim rather than a feature request, because the FDN with
its matrix near identity, its lines at chorus-length delays and its modulation up is a
bank of detuned voices summed, which is what a multi-voice chorus is.

So the question is measurable with what exists: does the continuum already reach it at
small size, low density and high modulation depth, and if not, which of the three is in
the way? `--regions` and `--density-sweep` cover the axis already; what is missing is a
short-size end to sweep and a metric for "chorus" as opposed to "early reflections",
which is probably detune spread rather than echo density.

Ready in the sense that the design question is the measurement — there is nothing to
decide until the sweep says whether the region exists. If it does, it earns a landmark
name beside Slapback and Plex. If it does not, the reason it does not is the interesting
result, and it goes in the engineering log either way.

Dogfooding also asks for a "tristereo chorus", which is the same question with a stereo
layout attached: if the continuum reaches a chorus at all, three detuned voices spread
across the field is a pan assignment over lines that already have `set_line_pan`.

**R74. Put the tap pattern on the panel.** The engine is built (ADR-0039): `multitap`
holds `Tap` and `TapSpine`, `StereoDelay::set_taps` takes a slice of up to `MAX_TAPS`,
`set_tap_spread` crossfades the image from the channels to the taps, and
`reverb-measure --bin taps` shows the layouts landing where they are asked for. Nothing
of it is reachable from the plugin, deliberately: the engine API goes in first and the
controls wait until the engine features are done.

What is left is the four parameters and where they go — Taps, Spacing, Decay and Spread,
which is the spine plus the crossfade. The room exists now that R70 removed the map: the
delay column stands at 506 points against 690, so a captioned group of four knobs at 121
fits with room over.

The open part is not layout but reach. A spine of evenly spaced taps does not produce the
layouts worth having — the PCM70 wants a centre tap and a trim on the first, and its third
tap is at 3.041 base times rather than 3 — so four knobs reach a bouncing even train and
nothing irregular. Either that is accepted and the irregular layouts arrive as presets
through `set_taps`, or the panel needs a per-tap editor, which is the sixteen-of-anything
problem D5 already refused once. Decide that before drawing anything.

**R75. Multi-tap inside the FDN, and whether a tap matrix is worth its stability
analysis.** Dogfooding sets the question out properly. The cheap version is a multi-tap
output of each line with no cross-line multi-tap feedback, which is R74's answer applied
to the network and carries no new stability burden. The expensive version is a genuine
multi-delay feedback network, where the transfer matrix is

    H(z)_ij = sum_k a_ijk z^-D_jk

for mixing coefficients `a`, tap index `k`, destination `i` and source line `j`, and
stability needs the roots of `det(I - H(z)) = 0` inside the unit circle — which is a
different and much harder criterion than the one this project currently leans on, where
an orthogonal `A` guarantees losslessness by construction (ADR-0001..0004) and all decay
comes from the explicit per-line gain. That guarantee is the reason the mixing matrix is
not exposed element-wise, so an MDFN is not a new topology dropped into `Topology`; it is
a different promise about why the network does not blow up.

Worth a null result either way, and the honest first step is cost rather than sound: if
the tap matrix measures indistinguishably from the cheap version, that is the answer and
it is worth knowing before any of it ships. The density knob is the right control surface
if it does ship, as dogfooding says — lines times taps is not something a user should
have to hold.

**R76. Say in the docs what the delay and the reverb actually share.** Dogfooding asks
how many lines the delay section uses and whether Structure controls it, and reports
being "a little confused because this seems like two parallel applications of the same
reverb core". They are not, and nothing currently says so.

`StereoDelay` holds `lines: [DelayLine; 2]` — exactly two, fixed, with a 2x2 cross-feed
matrix whose eigenvalue is 1 for any cross-feed, which is why it is stable whenever
feedback is below unity. `Fdn` holds up to sixteen with an N x N mixing matrix. Structure
controls the second and has no effect on the first. The two share lower-level blocks —
`DelayLine`, `OnePoleLp`, `Lfo`, `Character` — and share no network.

The related question is also worth answering in the same place: the Mix Topology selector
drives the feedback matrix only. Of the three matrices in an FDN, input distribution is
`input_focus` and `input_stereo`, output mixing is the per-line pan, and only the middle
one is what `Topology` selects — it also reassigns pans, but only because ring grouping
decides which lines are grouped, not because it sets the pan law.

Small, and it belongs in `reverb-core`'s crate header beside the real-time contract. S6
is the question of whether the two *should* be one structure; this is only the statement
that today they are not.

**R77. The dual-digital preset, which is probably already reachable.** Dogfooding asks
for 398 ms at 51 % feedback against 798 ms at 31 %, hard panned, with TC2290-style
modulation. Almost all of that is a preset rather than a feature: the delay has per-side
time, per-side feedback and a cross-feed that at zero leaves each side where it was, so
two independent hard-panned taps at different feedbacks is the machine as built, and
398:798 is very nearly the 1:2 the Range already covers.

Check it before writing any code — if it plays, this is an entry in the preset list and a
line in the README, and the only open part is what "TC2290 modulation" should map to
among the modulation controls that exist. If it does not play, the reason it does not is
a bug report about the delay, which is worth more than the preset.

**R78. More LFO shapes, and the asymmetry that makes a vintage chorus sound vintage.**
`LfoShape` is Sine or Triangle, which covers "smooth" and "how most classic flangers
move" and nothing else. Dogfooding wants more waveforms for the modulation application,
and names the interesting case: the analogue choruses worth copying are "asymmetric
sine-ish", which is not a shape in any table — it is a sine that rises and falls at
different rates, because the circuit charging the sweep is not the circuit discharging
it.

That makes this one parameter rather than a longer enum. A skew control over the existing
sine, where the centre is the sine there is now, reaches the vintage shapes continuously
and keeps `LfoShape` for the genuinely different curves. It is also the shape of decision
ADR-0029 prefers: a knob along an axis rather than a list of named modes, and the named
ones are then the landmarks on it rather than the only places you can stand.

Measurable with what exists in principle, but nothing currently measures an LFO's curve —
`--bin matrixmod` measures depth and rate, not shape. A sweep of skew against the
resulting modulation waveform is a small bin and would settle whether the asymmetry is
audible at chorus depths at all, which is the part most likely to be a null result:
at a few samples of depth, a skewed sine and a sine may differ by less than the
interpolator's noise floor.

Not Ready until that bin exists, and it belongs with R73, which is asking whether the
continuum reaches a chorus at all. If it does not, there is no modulation application to
put these shapes in.

**R79. The distinctness check flags a pair the regions do not explain, and the pair moves.**
With `--regions` averaging over mode layouts (R64), one collision survives at a time. It was
Room with Hall in four layouts of five. After ADR-0041 made the diffuser delays fractional —
a fix aimed at zippering, not at the landmarks — early echo density rose a little
everywhere and the flagged pair became **Ambience with Hall**, also four of five, while Room
with Hall fell to two of five. At equal decay Ambience and Hall differ by 0.072 in early
echo density, 0.020 in mid, 32 ms in mixing time and 0.023 in brightness: every one inside
the threshold that is supposed to earn a name.

That a modest DSP improvement swapped which pair is named is the third piece of evidence,
and the strongest, that the measure rather than the landmark set is what is wrong. The
others:

* The flagged coordinates are nowhere near each other, and the new pair is further apart
  than the old one. Ambience is density 0.55, size 0.60, 9 kHz; Hall is 0.85, 1.60, 4 kHz —
  nearly an octave and a half apart in size and 0.30 in density. A measure that calls those
  one region is not measuring size or density.
* Echo density saturates. Mid reads 0.968 against 0.988 and late 1.011 against 1.008, both
  pinned near unity, so above roughly 0.8 density the measure has no resolution left and
  only the early window still discriminates.
* The two axes move mixing time in opposite directions. A bigger room mixes slower and a
  denser one mixes faster, so Ambience's 146 ms against Hall's 114 ms is two large
  differences very nearly cancelling.

So the three candidate answers stand, and the first is now clearly the one to do:

* **The metric is blind here.** Add something that sees size directly rather than through
  diffusion rate — modal density, or the spacing of the early arrivals before the wash. If
  that separates them cleanly, the regions were always fine and the check was weak. This is
  also the only one of the three that does not change what the plugin offers.
* **The regions really are too close** and one should move. Harder to justify than before,
  since the pair that would have to move changed under a fix that was not about regions.
* **Decay is what separates them**, which the check deliberately ignores: Ambience suggests
  0.3 s and Hall 2.6 s. Uncomfortable rather than wrong, because `Coord` has no decay axis
  on purpose, and conceding it here would mean conceding the stance generally.

Blocks R66: adopting eight input diffusers moves early density where Ambience, Room and
Chamber live, and a change re-checked against a set with a known collision cannot be told
apart from the collision.

**R65. The modulation ramp does not start too late — null result, and what is left.**
The hypothesis was that `DensitySpine::mod_depth` ramping from 0.55 starves the middle of
the axis, and that moving the start earlier would fix the room point without touching the
ends. `ringing` now sweeps the density axis at a fixed size and decay, meaned over five
mode layouts, which is the measurement the ticket said to build first. It does not support
the hypothesis.

Below the ramp, where modulation is exactly zero, the tail is already as smooth as the
calibration: 29.0, 28.3 and 27.5 % spread at densities 0.30, 0.40 and 0.50, against an
ideally diffuse reference of 29.6 %. Readings below the reference are not a mistake — the
reference is a random field, and a random field fluctuates on its own, so a deterministic
network can be smoother than one. Zero modulation in the middle is not a deficit, and
starting the ramp earlier would be fixing something that measures fine.

What the sweep does show is a noisy shoulder just above the ramp's start:

    0.550   16 lines   mod 0.000   25.0 +/-  2.0 %
    0.575   16 lines   mod 0.039   25.5 +/-  0.9 %
    0.600   16 lines   mod 0.078   37.4 +/- 10.6 %
    0.625   16 lines   mod 0.117   26.0 +/-  1.8 %
    0.650   16 lines   mod 0.156   34.5 +/-  4.3 %
    0.700   16 lines   mod 0.233   25.6 +/-  2.2 %

The line count steps from 8 to 16 between 0.525 and 0.550, and 0.550 is one of the best
readings on the axis, so the step is not the cause either. The alternation is mostly
scatter: 37.4 +/- 10.6 overlaps 26.0 +/- 1.8, so these points are not reliably different
from each other, which is ADR-0012 and ADR-0027's lesson arriving in a third metric.

The one effect that survives is about consistency rather than level. Forcing depth at
density 0.60 and leaving everything else to the spine:

    mod 0.000   33.9 +/-  6.5 %      mod 0.233   30.0 +/-  4.8 %
    mod 0.078   37.4 +/- 10.6 %      mod 0.350   26.4 +/-  3.5 %
    mod 0.150   34.2 +/- 11.7 %      mod 0.500   30.5 +/-  2.1 %

The mean moves little and unreliably; the *scatter* falls from over 10 % to 2-3 %. So
modulation in the shoulder buys predictability across mode layouts rather than a smoother
tail on average, which is a different and more modest claim than the ticket made.

What is left is to decide whether that is worth a steeper ramp — not an earlier one —
reaching 0.35 ms by density 0.60 instead of 0.75. Not ready: five layouts is too few to
tell a scatter reduction from luck at points whose scatter is the thing being measured,
so the next step is more layouts at the shoulder alone, not a tuning change. The ticket's
original figure of 39.1 +/- 4.2 % at the room point could not be reproduced here and was
not taken at these settings — the sweep fixes size, decay and damping to isolate density,
so the two numbers are not comparable and the old one should not be quoted against this.

**R66. Eight input diffusers, for the middle of the density range.** R24 asked whether 8
buys anything over 4 and the answer is yes, but only in one place. Measured by rebuilding,
early echo density meaned over five mode layouts: at density 0.60 four stages read
0.325 +/- 0.041 and eight stages of the *same* 30.4 ms total read 0.458 +/- 0.027, which is
several times the scatter. Doubling the total length as well reads 0.527 +/- 0.047, so most
of the gain is the staging rather than the smear. At density 0.30 the figures are identical
to three decimals, because the spine has the chain bypassed there, and at density 1.00 they
are noise-dominated (+/- 0.112) and not monotonic, so no benefit is demonstrable at the top.
Cost was read as +6 % ns/sample at 16 lines from two interleaved pairs, with the note that
between-run drift is larger than that. The later three-runs-a-point measurement below finds
no cost at all, so treat the +6 % as the drift it was warning about.

So the shape is the one R24 guessed: the count wants to be on the density macro, high in
the middle and nowhere near the clean end. Not ready, for two reasons. The chain is a
fixed-size array, so a variable count means running the extra stages bypassed rather than
not running them, and whether that is a count at all or simply a second smear ramp is the
design question to settle first — see ADR-0029 on what is allowed to be a mode. And it
moves early density where Ambience, Room and Chamber live, so adopting it means re-checking
the landmarks and a round of play-testing, not just a constant. The four extra millisecond
values used for the measurement were picked to be distinct and non-harmonic, not tuned.

It is not a count: it is a second smear ramp, and the chain is already built for one.
`update_input_diffusers` scales every stage's gain *and* its delay from one scalar, down
to a single sample at the bottom, precisely so the control has no step in it — and
`Allpass::process` returns its input untouched at `g = 0`, so a stage at zero is already a
bypassed stage. A discrete count would therefore be adding a step to a mechanism built to
remove one, which is what ADR-0029 is about: a count here is a mode wanting a structural
obstruction it does not have. Eight stages always present, with stages five to eight
taking a gain lagged behind the first four's, is continuous, costs what the eight-stage
build already measured, and needs no new spine entry — the lag is a property of the chain,
derived inside `update_input_diffusers` from the single `g` the spine already sends.

That settles the first blocker. The second one stands and has got firmer: adopting this
moves early density where Ambience, Room and Chamber live, so it means re-checking the
landmarks — and R79 says two landmarks do not currently separate. Re-checking a change
against a set with a known collision in it cannot distinguish the change's effect from the
collision, so **R66 waits on R79**, which is an ordering this ticket did not have before.

Cost settles which chain to spend on, and it is not close. Rebuilt and measured three times
each, against a benchmark whose own run-to-run scatter is about +/-5 %:

    input 4, lines 4 (shipped)   553.7 ns/sample   (584.0, 574.8, 538.0, 530.7, 541.3)
    input 8, lines 4             554.9 ns/sample   (560.7, 545.3, 558.6)
    input 4, lines 8             979.1 ns/sample

Doubling the **input** chain is free — the two means differ by less than a fifth of the
benchmark's scatter. Doubling the **per-line** chain costs about 77 %. The reason is
structural rather than incidental: the input diffusers are eight allpasses outside the loop,
run once per sample, while the per-line diffusers are four per line and inside it, so at 16
lines they are 64 allpasses, each now doing a four-tap interpolated read (ADR-0041). So the
cheap count to raise is exactly the one this ticket is about, and `DIFFUSERS_PER_LINE`
should stay at 4 unless something measures a reason worth 77 % for it.

A runtime count is the wrong framing for either, and cheaply so: `Allpass::process` returns
its input untouched at `g == 0` after a write and a branch, with no interpolated read, so
stages held at zero already cost almost nothing. That is what makes the second-ramp design
above both correct and affordable — eight stages always allocated, the last four ramping in,
no count anywhere.

One caution for whoever builds it. The cost figures above came from a build with four extra
delays *added* to the chain, which roughly doubles its total length, where this ticket's
density figures came from eight stages sharing the original 30.4 ms. Those are different
changes and only the cost is common to both, since cost follows the stage count and not the
delay values. The early-density numbers from the added-length build went the other way at
most landmarks, so the delay values are doing real work here and the eight chosen ones need
picking on measurement rather than inherited from the four.

**R19. The density macro's residual zipper is now smoothable.** The quantisation is fixed
(ADR-0041): `Allpass::delay` is fractional and read with `tap_cubic`, and `feedback_gain`
takes a fractional loop length, which was the second half — fixing the delays alone moved
the input chain from 14.21 % of output RMS to 2.23 % and left the per-line chain untouched,
because the decay gain was still computed from a rounded loop. Three of the six targets
never needed anything: scatter, pan spread and modulation stay at the floor, and pan spread
does not survive into the plugin anyway, since Width calls `set_pan_spread` again right
after the spine.

What is left is a different problem from the one the ticket opened with. Line diffusion's
boundaries over 1 % of RMS fell from 2847 to 51 on a sixteen-second sweep but barely moved
on a one-second sweep, which is the signature of ordinary per-block parameter motion: the
residual scales with how fast the control moves, so a smoother *would* now work, where
before it would not have. Ready, and cheap — the smoothing belongs on the plugin's side of
the spine, since `late_density` is read once a block with `.value()` rather than smoothed,
and nothing in `reverb-core` should grow a smoother for it.

Two caveats for whoever does it. The remaining worst-case figure is dominated by one
structural event rather than by the sweep: `Allpass::process` returns its input untouched
at exactly `g == 0`, so the whole per-line chain switches between bypassed and active as
density leaves zero. Starting a sweep at density 0.05 instead of 0 drops line diffusion's
worst from 25.88 % to 18.91 %, which is how much of that figure the switch is. And `lines`
is not in scope here at all — it is R80.

**R80. The line count change is a structural click, not a parameter step.** Split from
R19, which measured it at 194 % of output RMS — louder than the signal, and an order of
magnitude above every other density target. `set_lines` is idempotent, so this is not a
redundant call: changing the count calls `redistribute`, which recomputes every line's
prime delay geometrically between `MIN_MS` and `MAX_MS` for the new count, so going 8 to
16 moves all sixteen delays and starts eight lines from zero state while the others are
full. The network then takes most of a T60 to re-settle.

Three ways out, cheapest first.

* **Make the count change non-destructive.** If the first `n` delays were identical at `n`
  and at `2n` — a dyadic layout rather than a fresh geometric spread per count — then
  growing the network would leave every existing line's delay, and its contents, exactly
  where they were, and only the new lines would start from silence. No crossfade, no second
  network, and the existing tail simply continues. The design question is whether a dyadic
  spread can still satisfy the primality and spacing the mixing relies on; `--bin taps` and
  the existing delay-choice tests are where that gets answered.
* **Crossfade between counts.** The obvious fix, and the expensive one: it means two
  networks running at once for the duration, which is precisely the duplicated signal path
  ADR-0029 asks for a structural obstruction before allowing. Needs that argument made
  rather than assumed.
* **Leave it.** Defensible if the count only ever changes while the user drags Density, and
  a click under a moving macro is a different complaint from a click under automation. Not
  defensible for automation or preset recall, which is the case to decide on.

Not ready: the first option is a design question about delay selection, and nothing has yet
measured whether a dyadic spread holds the density and decay the geometric one delivers.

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

**R22. Input focus starves every ring but one, which is the skew.** Four rings
over eight lines gives two members each, and a ring of two has two positions opposite each
other. Line 0 holds one of them, input focus sends everything there, and the image leans
that way. Measured over the whole range, the lean is not a special case of two-member
rings but a trend in the group count, worst where the rings are shortest:

    rings    first 250 ms   first 1 s      full 4 s
        1         +0.082      +0.065        +0.064
        2         +0.222      +0.143        +0.142
        4         +0.302      +0.190        +0.189
        8         +0.000      +0.000        +0.000

Without input focus every row sits inside +/-0.03, so the skew is the interaction of the
two controls and not the rings alone. Feeding one channel measures identically to feeding
both, to three decimals, in every window and at every count — which also closes R20.

The cause is now known, and it is not the pans. At full input focus the per-line input
gains on eight lines are `[2.83, 0, 0, 0, 0, 0, 0, 0]` — only line 0 is fed — and rings
never cross, so **every ring but line 0's receives nothing and is silent**. With two rings
and separation 1.0 the pans read `[+1, -1, +1, -1, ...]`, ring 0 entirely right and ring 1
entirely left, so the one ring that sounds is the hard-right one and the entire left side
of the field is switched off. That is the skew, in its most extreme form, and it explains
why no pan pattern fixes it: the problem is the input vector, not where the lines sit. It
also explains why the lean grows with the group count, since a shorter fed ring reaches
less of the field.

**Dropping the group count is the wrong fix, and the earlier draft of this ticket was wrong
about what it costs.** `reassign_pans` computes `centre = if groups <= 1 { walk }`, so with
one group Ring Separation has no effect at all — it is only meaningful across groups. So
deleting the count does not leave "one ring plus Ring Separation"; it leaves Ring Separation
inert, which means deleting that too, and with it the dual-mono tail that
`full_separation_collapses_each_ring_onto_one_pan` exists to guarantee. Two rings pinned hard
left and hard right, fed by stereo input placement, is two separate reverbs from parts that
already exist, and it is the one thing the group count buys that nothing else does.

Ready, and the fix is small: make input focus target the first member of *each* ring rather
than line 0 alone — index `i < groups` instead of `i == 0` in `recompute_input_gains`. Focus
then means "one entry point per circuit" rather than "one entry point, and the other circuits
get nothing", which is what it already says it means on a single ring. Expect it to remove
the skew outright, since the entries land in every ring at their own pan positions, and to
leave dual mono and the count intact. `ringpan` is the measurement and already reports the
skew per count, so the before and after are directly comparable.

What remains genuinely open is the complaint underneath, which is about *names* and not about
this skew: Mix Topology, Ring Amount, Ring Separation and Input Focus are four controls whose
interaction nobody predicts from their labels. That is an editor and naming problem, and
fixing the starvation does not touch it.

The last row is also worth keeping. At `groups == lines` the ring length
is 1, the shift wraps to zero, and `build_rings` emits the identity: the top of the control
is a bank of independent delay lines, which is exactly what `Scatter` at scatter 0 already
gives. One structure reachable two ways, which is the case ADR-0029 asks to be argued rather
than assumed.

What stands against the count is now only that its top end duplicates a state Scatter at zero
already reaches, which is an argument for trimming the choice to 1, 2 and 4 rings rather than
for deleting the control.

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
  This was R21, since rewritten as controllable feeds and now built - those made series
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
  S6 deferred and R21 having made the two machines routable, this is the position the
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
  this that surprised R21: the pre-delay was written `fed + delay_out * send`. R21 acted on
  it, putting a level on that `fed`, and the pre-delay is now written
  `fed * in_to_reverb + delay_out * send` so the two halves can run in series.
* **Micropitch is not an early control at all.** It runs on the summed wet, after both
  halves and after the gate, ahead of the post filters so the detuned copy stays in the
  same band. "MP Mix plus Delay Level" interact only because Delay Level decides how much
  delay is in what micropitch widens.
* **Genuinely global**, in that they sit outside both halves: Mix, Output, Channel Mode,
  the two post filters, micropitch and the wet-output gate position.

So the UI question has a real answer: there is no early control that is secretly global.
There is a *post* cluster that is global and is currently scattered, which is the grouping
worth making. R40 owes it, and R40 now waits on R69.

**D10. egui, and not iced.** Dogfooding suggests iced for a more powerful editor. The
survey that chose egui is in S2's history: of the three adapters, egui is immediate-mode
with trivial custom painting, vizia is the most polished route, and iced is declarative
with more verbose canvas work. This project's UI problem is not laying out rows neatly —
it is drawing things that are not sliders at all: sixteen lines as a time-against-pan
scatter, a live EDC curve, the feedback matrix as a heatmap. The region map used to head
that list and R70 removed it, which weakens the example without touching the argument —
the remaining three are still custom painting over live state, which is where a
declarative toolkit costs the most and immediate mode costs the least. Staying on egui, and
the answer would only change if the editor turned out to need real widget composition rather
than real drawing.

Cleared in this round: **D1** was resolved when the modulation rate and depth were
exposed. **D2** (per-line pan clobbered by pan spread) is dropped — per-line pan is not
becoming a plugin parameter, so the override flag it wanted has nothing to serve.
**D3** became R34, answered by ADR-0040, and **D4** became R38. **D6** is settled: the
per-band table is the quotable figure and broadband is not a decay time, per ADR-0023.

---

**D11. The generalised-engine proposal, and what it shares with S6.** Dogfooding proposes
changing tactic: make `reverb-core` a general FDN engine for any time-based effect, then
split the applications into a modulator (chorus, flange), a delay (ping-pong, circular,
dual mono, micropitch), a reverb (taking the post gate with it), and a future tremolo —
on the grounds that this ends both the UI crowding and the cross-module coupling.

It is the same destination as S6 approached from the other side. S6 says the FDN should
*be* the delay, because at density zero it is a bank of independent delay lines; this says
the FDN should be an engine that several applications instantiate. The second framing is
better on the UI problem, because four applications each showing their own controls is a
smaller panel than one application showing all of them, and R70's slack figures say the
panel problem is real. It is worse on the central claim, because an engine with four
applications on top is four effects again, and ADR-0028's whole point is that delay and
reverb are one structure walked by one control. Density walking from delay to wash is not
a thing you can do across an application boundary.

The cost is the same either way and S6 states it: the musical delay identity is a cluster
of a dozen controls that live per side, and the FDN holds everything per line. That
rewrite is the work, whichever way the applications are drawn on top of it afterwards.

Not a decision to take from a dogfooding note. What would settle it is R76's statement of
what the two actually share today, then an honest list of what a "general engine" would
have to expose for a chorus — which R73 is already asking from the measurement side, since
a chorus may turn out to be a region of the existing continuum rather than an application
of an engine.


## Performance

**P1. SIMD across lines, not a block transpose.** Measured rather than guessed, and
re-measured after ADR-0041 made the diffuser reads interpolate, which moved every figure
R13 originally took. Three runs a point, on a benchmark whose own scatter is about +/-5 %:

    1 line    59 ns a sample      8 lines   251 ns a sample
    4 lines  148 ns a sample     16 lines   534 ns a sample

That is roughly 20 ns fixed for the input diffuser chain and 32-35 ns a line, against 29 ns
and 16 ns before. The per-line figure more than doubled, which is where four allpasses each
doing a four-tap interpolated read went. It makes the case for this ticket stronger rather
than weaker: per-line work is now about 96 % of the total where it was 80 %.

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
not need it: R21's controllable feeds give series and parallel routing today, the halves are
named Early and Late, and the FDN's own continuum is real and measured even if the front
delay is the one with the musical controls. What this costs is the claim, not the plugin.
See R55 for the two cheaper directions and which of them the front page should reflect
while this is deferred.

**S7. Roland Dimension D, and why its four buttons are the problem.** Dogfooding raises
it and files it as a stretch goal in the same breath, for the right reason: the Dimension
D's whole interface is four latching buttons, and combinations of them are part of how
the box is used. That is modes, plainly, and ADR-0029 wants a structural obstruction
rather than a convenience before anything here becomes one.

The honest position is that the four settings are points in a space this plugin would
rather expose continuously — chorus depth and rate against stereo width — and that a
continuous version is not a Dimension D, because what people want from it is those exact
four sounds. Reproducing it means reproducing the buttons, and reproducing the buttons
means a mode switch for a module that does not exist yet.

Related to R73, which asks whether the FDN already reaches a multi-voice chorus. If it
does, the Dimension question narrows to whether four fixed points on that continuum are
worth naming — which is what `regions.rs` already does for reverbs, and would be a
landmark set rather than a mode.

**S8. Separate outputs for the wet returns.** Dogfooding files it as a stretch goal: send
micropitch to outputs 1/2 and the reverb to 3/4, so a DAW can treat the wet returns
separately. The appeal is obvious and the cost is not in the DSP — the signal is already
split at that point — but in the plugin's bus layout, which is stereo in, stereo out
today, and in every host handling extra output buses differently.

It also cuts against the one-structure stance in a way worth naming: separate outs make
sense exactly when the halves are separate effects, and R21's controllable feeds were
built on the premise that they are positions on one chain. Worth having, but not before
the chain stops moving.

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
