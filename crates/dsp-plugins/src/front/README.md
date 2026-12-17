# front

One directory per exported plugin, each with its own `README.md`: what it is, what each
control does, and why the panel has the shape it has. Those pages would otherwise sit in a
module header, and the headers grew faster than the code did.

**Nothing in here is shared.** A front end that wants a control another one has reaches
*down* for the parameter group rather than across for the front end, so these are a listing
of what the suite exports rather than a hierarchy to read.

| Front end | What it is |
| --- | --- |
| [Lab](lab/README.md) | Every column and every control, over the whole engine |
| [Modulation](modulation/README.md) | Chorus, vibrato and flange over one swept delay |
| [Tremolo](tremolo/README.md) | Tremolo, auto-pan and harmonic tremolo, through an amplifier |
| [Phaser](phaser/README.md) | An allpass cascade, whose notches sit where no delay can put them |
| [Micropitch](micropitch/README.md) | Two voices, each detuned a little and each able to start late |
| [Spring](spring/README.md) | A spring tank, and the one operator the network does not have |
| [Dual Delay](delay/README.md) | Two delay lines, a medium and a sweep over both |
| [Mono Delay](mono/README.md) | One line read once: the delay with nothing to talk down |
| [Mega Delay](mega/README.md) | Two tap engines in parallel, each with its own time and grid |
| [Multitap Delay](multitap/README.md) | One line read from four places, each with its own sweep |
| [Reverb](reverb/README.md) | One network at the dense end of the axis, and no early reflections |
| [Flutter](flutter/README.md) | A compressor with an oscillator inside its detector |
| [Ring](ring/README.md) | One carrier, from slow tremolo to hard ring modulation |

## What goes where

- **A front end's own page** is the standing description of that plugin. It is rewritten in
  place when the plugin changes, because it describes what is true now.
- **A decision about more than one front end** is a section below, in this file.
- **A control's hover text** is this plugin's `help.rs` when it is the only plugin showing
  that control, and `src/help/`, beside the component, when more than one shows it.
- **A decision about a component** is a section in that component's folder, under
  `crates/dsp-core/src/`. A page here that says "because X" cites the path.
- **A decision that governs more than one crate** is still an ADR, in `docs/adr/`, and there
  are about a dozen of them.
- **Measured figures belong to `dsp-measure` and the top-level `README.md`**, which
  regenerate them. A page here names a control and a direction, never a decay time.

## Decisions

### The Delay front end is a chain over the stereo delay, and its taps are a grid

A front end is either a *chain over the core*, assembling the components it needs, or a
*view of `Engine`*, composing parameter groups and resolving through the shared engine. The
Delay was a view, and the reason was the `Circulating Delay` preset: a delay-family preset
that ran *entirely* on the FDN, at eight lines and a ping-pong ring with the stereo delay
silent. A front end built on `StereoDelay` alone could not play it.

**That cost forty parameters.** The Delay held five groups it never showed — the network's
interior, the tremolo, the feed matrix, the gate and the detuner — at their defaults for the
life of the instance, because the shared resolve reads every group whether or not a panel
offers one. It also cost a rule enforced by a test,
`no_delay_preset_needs_a_group_the_panel_hides`, because writing a parameter the host never
registered trips a debug assertion in the wrapper rather than being ignored.

Two things changed the premise.

**The circulating layout turned out to be reachable on one line.** The PCM70's Circular
Delays was chased for some time on the assumption that the preset needs a second
recirculating tap, and measured its way to the opposite conclusion: the trick is that the
loop is the *whole cluster* rather than its first step. Put the base read at the end of the
pattern and the earlier arrivals at negative spacings — shorter reads on the same line,
causal, and long supported. The measured train is 292 ms right, 584 left, 876 centre, then
1168, 1460, 1752, hard panned throughout and 6 dB a lap. **Nothing a delay is asked to do
needs a network.**

**The thing actually missing was a control surface.** `Tap` has been public, and `set_taps`
has taken a slice rather than a spine, specifically so a layout like that could be written —
and no panel ever exposed it. `TapSpine`'s three axes describe even trains: its gains fall
monotonically from unity and its pans are a fixed alternation, so "two hard-panned taps and a
centre one with the first trimmed 3 dB" is not a point in that space. The sound was reachable
from a preset's literal `Settings` and unreachable from any knob.

So the Delay is a chain over `StereoDelay`. It owns its parameters outright, holds no groups,
and composes the delay, a ducker and an output stage; the Continuum and Tail columns left the
panel with the network they belonged to. **Its taps are a grid, not a spine** — four taps,
four controls each, laid out as the Modulation front end's voices are. And **the
settings-to-delay mapping moved to `dsp-core`**: `controls::delay::DelaySetting` holds every
setting a stereo delay has and applies them, and `Settings::apply_to` builds one and
delegates. There are two callers now and there was nearly a second implementation, which is
the drift `dsp-core/src/instrument/README.md` exists to prevent. It sits in `controls` rather
than beside the component because applying it reaches sideways into `CharacterSpine`, and
`effects` may not reach up into `controls`.

Three alternatives were rejected. **Keeping the engine view and holding the continuum and
tail at their delay defaults** is a smaller diff, but it keeps a front end carrying an FDN it
can never use, and the parameter count would have gone up rather than down. **Keeping a single
Reverb Out knob** so the network stays dial-able behind the repeats would have kept all twelve
delay-family presets playable unchanged; rejected as a half-measure, because one reverb control
with nothing to shape it is a worse answer than either end. **Exposing all six of `Tap`'s
fields** is twenty-four parameters for the grid against sixteen, and the two left out have no
echo-train meaning; they can be added without moving anything if a sound asks for them.

**Two presets did not come across.** `Dual Mono Delay` and `Circulating Delay` were network
sounds, and a front end with no network cannot honestly carry them. Both still load in the Lab,
which shows every family. **A saved session keeps what its ids match**: the VST3 class id and
the CLAP id are unchanged, because this is still the Delay, so the controls that survived keep
their values and the rest arrive at their defaults.

**What is still missing is diffusion.** The forum account the PCM70 preset is usually quoted
from calls it "the real magic" — the repeats getting fuzzier each lap, smearing transients.
That is now built, and `dsp-core/src/effects/stereo_delay/README.md` is where the ceiling and the
loop-length correction are argued.

### Two lines and a tap grid are two plugins, not two halves of one

One panel held two independent times *and* a four-tap grid, which is how `StereoDelay` is in
fact built — the taps are extra reads on each line, and `tap_spread` is literally the axis
between the two: at 0 a tap is heard where its own line is, at 1 where its `pan` says. So the
structure supports both at once, and the project's own rule is one structure where one
structure will do.

**The structure supports both, but it does not support both *well*, and the obstruction is
specific rather than a matter of taste.** A tap's read position is per channel:

```rust
let centre = current[ch] * (1.0 + tap.spacing);
```

while its image is not — at full spread,

```rust
pan_gains(own + (tap.pan - own) * tap_spread)
```

ignores `ch` entirely. So with Time L ≠ Time R every tap is heard **twice, at one point in the
image, at two different times**. That is not a layout anyone would place; it is the smear a
layout turns into when the panel lets both ideas be set at once. Either the grid grows a
per-side column it has no room for, or the two times are held equal — which is to say the
plugin has to decide which of the two it is.

So: **Dual Delay** owns two times, two offsets, two feedbacks and a cross-feed pair, with one
tap. **Multitap Delay** owns one time and the full six-field grid. **The split was already
there in the presets before anyone proposed it:** of the delay family's named starting points,
only the single-tap one unlinked the times, and both multi-tap layouts kept them linked.
Nobody had written that rule down.

What each can now do that the shared panel could not: the Dual Delay can state an **asymmetric
cross-feed**, which needed the core change in `dsp-core/src/effects/stereo_delay/README.md`, and can link
the right feedback to the left by the ratio of the times, so two lines at different times decay
at one rate. The Multitap can give each tap its **own sweep depth and phase** — four taps a
third of a turn apart at four depths is a tri-chorus, which one delay line otherwise cannot be.
Those two grid rows exist only because the second time left.

The identities are new and disjoint, so a session mixed with the Delay still loads the Delay.

### Two tap engines, because widening one is what that split closed

A real sound is unreachable from either of those two: a figure at one time *against* a figure
at another. The Dual Delay has two times and no way to place anything within them; the Multitap
places four arrivals but only inside one lap. The obvious route is to open the one engine up —
two times and eight taps on the structure that already has two lines. That is exactly the shape
measured and rejected above, and growing the grid does not change the arithmetic: **more rows
of positions that stop being positions is a worse grid, not a bigger one.**

So the Mega Delay holds **two tap engines** rather than one wider one. Each is a `StereoDelay`
with its own time held across both its lines and its own four-tap grid. They run in parallel
from the same feed, neither hearing the other, and a per-engine level balances them. Each grid
is therefore unambiguous in exactly the way the Multitap's is, because each engine is in exactly
the Multitap's situation. **The thing that is new is the pair.**

`TapEngine` is the parameter group this rests on. The Multitap nests it without an id prefix,
so every control keeps the id it shipped with and saved patches still load; the Mega nests two
with prefixes `a` and `b`. The resolve and the panel functions take one engine and are called
once by the Multitap and twice by the Mega. Nothing is a second copy.

**This is a duplicated signal path, which the project treats as a last resort.** ADR-0029 asks
a second path to point at a structural obstruction rather than a convenience. The obstruction
here is the grid's and it is measured; the alternative is not a simpler plugin but a grid whose
positions are not positions. **It is worth stating plainly that this is an argument from
obstruction and not from preference.**

**The panel is large.** Two six-row grids stack to most of two thousand points tall. This was
expected rather than discovered, and it is the cost of showing both patterns at once; putting
one behind a tab would hide half of a patch whose point is the relationship between the halves.

**A preset here has to need both engines.** One that silences an engine, or sets the two alike,
is a Multitap patch on a panel twice the size. `every_preset_needs_both_engines` keeps those
out, in the same spirit as the Dual Delay's `every_preset_actually_uses_both_lines`.

**Parallel, not in series.** A chain would make B a treatment of A's output rather than a second
figure, which is a different effect and one the host already provides by putting two Multitaps
in a row.

### The engine split is over times only, and a level is the switch a count was pretending to be

Three things on the two tap panels turned out to be controls that could not be used, or could be
used to say two contradictory things at once.

**The Count selector and the Level row** are two ways of saying one thing, and they could
disagree: a count of two with the third tap at 80 % drew a knob that was set, lit and silent.
Nothing resolved the contradiction, because the resolve read the count and the panel drew both.
So **Level is the on switch**, and there is no Count: the grid's length is the index of the last
tap whose Level or Send is above zero, and the same function (`live_taps`) decides what the panel
draws and what the resolve reads, so the two cannot disagree. A hole in the middle does not
shorten the grid — a quiet T2 between two loud ones leaves T3 and T4 reachable. A tap count is no
longer a thing a preset can state; every preset's levels already agreed with its stated count,
checked by a migration test before the field was removed, so no preset changed.

**The Multitap's cross-feed** only moves the output when the two sides carry different signals.
That plugin is one line read four times, so its two sides are the same line, and the control
measured dead everywhere except Stereo → Stereo below full Spread — and the one preset that set
it sits at full Spread, where it is dead twice over. Removed rather than hidden: the resolve asks
for `(0.0, 0.0)` and a test keeps the parameter id gone.

**The Mega's two medium boxes and two modulation boxes** came from applying the two-engine
argument to the whole parameter group. That argument is about *times*. So the split is over
times, and over what a line does to its own repeats: the Mega holds two engines with their own
time, offset, feedback, damping, diffusion, spread and grid, and *one* medium and *one* sweep
between them. **Two engines through one tape machine is an ordinary patch; two tap grids on one
time is not.** Damping and diffusion stayed per engine and moved out of the Medium box into the
Line box to say so. The case that decides it is `Near and Far`: a bright figure in front of a
dark one is a damping cutoff — 11 kHz against 2.8 — not a device, and sharing the device costs
that preset nothing.

**The spacing dials read one unit at a time.** A toggle above the row switches the whole row
between multiples of the base time and milliseconds. It is a view select: it writes to
`unit_state`, which is `#[persist]` rather than a parameter, so it is not automatable and cannot
be a second way to set a time.

The Mega's panel went from 2212 points tall to 1646, and the two engines now sit side by side
rather than stacked — beside its grid, an engine's Line box left a hole six knob rows deep, and
two of those made a panel taller than a screen. Three of its presets carried a medium on engine B
only, so the shared value is B's and now reaches A as well; `Near and Far` is the one where that
is a real loss, and its character came down from 0.7 to 0.45 because both figures run through it.

### The channel menu says what arrives, and nothing else

Every delay panel carried a four-way menu: Mono → Mono, Mono → Stereo, Stereo → Stereo, Dual
Mono. It answered three questions at once — sum the input, sum the output, keep the sides apart —
and two of those are things the patch already decides. Measured, one plugin at a time, by
rendering the same impulse through every mode and taking the largest sample the output moves:

| Plugin | Mono → Mono against Mono → Stereo | Dual Mono against Stereo → Stereo |
| --- | --- | --- |
| Mono Delay | 0.000000, and 0.000021 with Jitter at full | 0.000000 |
| Multitap | live, and the pan row reaches it | 0.000000 |
| Mega | live, and the pan row reaches it | 0.000000 |
| Dual Delay | live, and nothing else reaches it | live, and cross-feed 0 reaches it |

The Mono Delay's two sides are one line at one time with no pans and no cross-feed, so its output
is already identical on both sides and summing it is a no-op; the −93 dB figure is Jitter
de-correlating the two lines' modulation by a hair. The tap delays have no cross-feed at all, so
there is nothing for Dual Mono to isolate. **That leaves one position carrying its weight in a
way nothing else reaches:** Mono → Mono on the Dual Delay, which is the only delay with no pan or
width control.

So the menu is **Input: Mono or Stereo**, deciding whether the two incoming channels are summed
before the line, and nothing else. Width is the patch's — the tap delays' pans and Spread, the
Dual Delay's two times and its cross-feed pair. Independence is the patch's too: the two Dual
Delay presets that wanted it now say `cross_l: 0.0, cross_r: 0.0` in their own figures rather
than relying on a mode to overrule a knob behind the user's back.

The engine's `Channels` keeps all four combinations. It is the vocabulary `dsp-measure` works in,
and a measurement of one combination is not a measurement of another. **What narrowed is what a
panel offers.**

A mode no longer moves a control the panel is showing: the Dual Delay's Cross L and Cross R were
greyed out in Dual Mono, which is a dial that looks disabled for a reason living in a different
box, and both are now always live. The Dual Delay lost its only way to sum the wet to mono in one
move — the one real casualty, and worth a Width control rather than a menu entry, because a width
that only has two values is the problem this record is about.

## Retracted

### Two lines are one when their writes agree, not only when their settings do

The Dual Delay feeds **both** lines the same signal unless the source is genuinely stereo.
`Ping Pong` shipped centred because of that and was caught by ear; the guard written afterwards
compares the four pairs a preset can differ in — times, offsets, feedbacks, cross-feeds — and
calls a preset dual if any differ. `One Way Cross` differed in its cross-feeds, 0.0 and 1.0, and
**was still mono.** It was found by ear, from a test bundle, exactly as `Ping Pong` had been.

The arithmetic says why. With `direct = 1 - crossfeed`, the two writes are

```text
  L = in + f_L (1 - c_l) + f_R c_l
  R = in + f_R (1 - c_r) + f_L c_r
```

whose coefficient vectors on `(f_L, f_R)` are `(1 - c_l, c_l)` and `(c_r, 1 - c_r)`. They are
equal when

```text
  c_l + c_r == 1
```

and then, at equal times and equal feedback with a mono source, the two lines hold the same
samples for ever. `c_l = 0, c_r = 1` is **the extreme case of that condition, not an escape from
it** — the opposite of what the preset's name suggests, and why a guard reading parameters could
not see it. The symmetric case the old rule did describe, `c_l == c_r`, is a different route to
the same place.

So the guard renders. `every_preset_measures_different_on_the_two_sides` plays an impulse through
each preset from a **mono** source and requires the two outputs to differ by more than 1e-3
somewhere. The parameter check stays, because it names which pair to reach for; this one is what
decides. `One Way Cross` gets two times, 360 and 540 ms: the lines still hold identical samples,
since `c_l + c_r == 1` is what the preset is *for*, and a different read is the only thing that
can part them.

Found by ear twice, by a test never. **The lesson is narrow: a guard over a plugin's parameters
is a guard over what someone thought the parameters meant.** The thing that is heard is samples,
and samples are cheap to render in a test.

### The resolve reads the control, not the atomic beside it

`range_state` exists for the two time formatters, which are closures with no parameters to read.
Resolving through it made every millisecond played depend on something else having refreshed it
first, and it cost a preset in exactly that way: `Circular Delays` asks for 876 ms on the Long
range and landed at 175 ms, which is the same fraction of Short, with the knob reading 876
throughout. The test leaves the atomic deliberately wrong.
