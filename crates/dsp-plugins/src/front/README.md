# front

One directory per exported plugin, each with its own `README.md`: what it is, what each control does, and why the panel has the shape it has. Those pages would otherwise sit in a module header, and the headers grew faster than the code did.

**Nothing in here is shared.** A front end that wants a control another one has reaches *down* for the parameter group rather than across for the front end, so these are a listing of what the suite exports rather than a hierarchy to read.

**Two kinds, and the words for them are worth having.** A **view of the assembly** composes parameter groups and resolves through `dsp_core::Engine`, which is one particular chain; the Lab and the Reverb are the two. A **chain over components** assembles the pieces it needs from `dsp-core` and holds no engine at all; every other front end is one of those. Which a front end is decides almost everything else about it: what its presets are made of, whether `dsp-measure` can play them, and whether it has to hold groups its panel does not draw. The Delay moved from the first kind to the second and `DEAD-ENDS.md` is why.

| Front end | What it is | Backed by |
| --- | --- | --- |
| [Lab](lab/README.md) | Every column and every control, over the whole engine | the assembly |
| [Modulation](modulation/README.md) | Chorus, vibrato and flange over one swept delay | components |
| [Tremolo](tremolo/README.md) | Tremolo, auto-pan and harmonic tremolo, through an amplifier | components |
| [Phaser](phaser/README.md) | An allpass cascade, whose notches sit where no delay can put them | components |
| [Micropitch](micropitch/README.md) | Two voices, each detuned a little and each able to start late | components |
| [Spring](spring/README.md) | A spring tank, and the one operator the network does not have | components |
| [Dual Delay](delay/README.md) | Two delay lines, a medium and a sweep over both | components |
| [Mono Delay](mono/README.md) | One line read once: the delay with nothing to talk down | components |
| [Mega Delay](mega/README.md) | Two tap engines in parallel, each with its own time and grid | components |
| [Multitap Delay](multitap/README.md) | One line read from four places, each with its own sweep | components |
| [Reverb](reverb/README.md) | One network at the dense end of the axis, and no early reflections | the assembly |
| [Flutter](flutter/README.md) | A compressor with an oscillator inside its detector | components |
| [Ring](ring/README.md) | One carrier, from slow tremolo to hard ring modulation | components |
| [Settle](settle/README.md) | A bell cascade cutting the bands a detector says are ringing | components |
| [Voicing](voicing/README.md) | Sines at intervals of the partials a detector reads, heard only through rooms of their own and added to the input | components |
| [Cascade](cascade/README.md) | A network whose own resonances, read off its tail, ring longer than the rest of it and can be fed back at an interval | components |
| [Character](character/README.md) | One medium and how hard it is driven, out of any loop | components |

## What goes where

- **A front end's own page** is the standing description of that plugin. It is rewritten in place when the plugin changes, because it describes what is true now.
- **That page opens with its signal path**, a `text` diagram drawn from `play` and the components it calls, and a few lines on what the drawing cannot say: which part is a loop, what listens to what, and what is outside every loop. A change to `play` that the drawing no longer matches is a change to the page as well. A component's own loop is drawn once, on the page of the plugin that shows it most plainly, and cited from the rest: the delay line's is on [Dual Delay](delay/README.md).
- **A decision about more than one front end** is a section below, in this file.
- **A control's hover text** is this plugin's `help.rs` when it is the only plugin showing that control, and `src/help/`, beside the component, when more than one shows it.
- **A decision about a component** is a section in that component's folder, under `crates/dsp-core/src/`. A page here that says "because X" cites the path.
- **A decision that governs more than one crate** is still an ADR, in `docs/adr/`.
- **Measured figures belong to `dsp-measure` and the top-level `README.md`**, which regenerate them. A page here names a control and a direction, never a decay time.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## What is the panel's own, and what is not

The arithmetic a panel decision rests on usually belongs to the component. Two of these do: why two line times and a tap grid cannot share a panel, and when two delay lines hold identical samples, are both in `dsp-core/src/effects/stereo_delay/README.md` and are cited rather than restated here. What is this folder's own is the one rule below.

**A panel states sizes in knob cells and rows its sections.** `editor::cells` is how wide and tall a picture is said to be, and `editor::section_row` is what makes a row of boxes end level; neither asks a panel to count its own rows, and a panel that reaches for a raw point size is usually about to disagree with the knobs beside it. A box with one or two knobs in it beside a picture takes `compact` instead, which keeps its own height; a render is what says which a section wants. `../editor/README.md` has the case.

**A panel builds its voices and holds its table, and draws neither.** `editor::preset_menu` is the factory list and `editor::sweep_view` is the picture of a sweep, so what stays here is the part a front end alone can know: which presets there are, when a loaded name stops being true, and what counts as a voice. `../editor/README.md` has the line between them.

**One function decides the grid's length.** It is the index of the last tap whose Level or Send is above zero, and `live_taps` is asked by both the panel and the resolve, so the two cannot disagree. A hole in the middle does not shorten the grid: a quiet T2 between two loud ones leaves T3 and T4 reachable.

## Decisions

### A chain front end's presets are figures, not a resolved `Settings`

A front end that is a chain over components has no engine for a `dsp_core::Settings` to resolve against, so each one carries a local table instead. ADR-0053 says presets are re-cut per front end rather than re-tagged, and the local table is what re-cutting turned out to mean: mjcourte/reverb-lab#74 asked what `PresetId` and `Surface` are for a chain, and the answer is that a chain needs neither, a figure in a table being already in the units its own controls work in.

Every field in one of those tables is a control on the panel, deliberately. A preset that set something the panel does not show would be a patch nobody could get back to by hand. Out Gain is the standing exception in the other direction, written by none of these tables, which is why each one declares it exempt. On a send, Mix and the Modulation's Dry join it, below. The engine-backed front ends go the other way: a core preset carries a measured make-up there, so that every entry in the list gives back the level it was given, and `dsp-core/src/instrument/README.md` is the reading and the reason.

**The re-cut is complete, and the core list no longer holds the originals.** Every delay and modulation sound the single plugin shipped now lives on the panel that owns it:

| Was, in the core list | Is, and where |
| --- | --- |
| Slapback, Tape Echo, Bucket Brigade, Lo-Fi Digital | Mono Delay, at the same time, feedback, damping and character, and offered by the Multitap and the Mega |
| Dotted 8th (sync) | Mono Delay as Dotted 8th, the division being the panel's own, and offered by the Multitap and the Mega |
| Ping Pong Delay | Multitap as Ping Pong, re-cut: hard-panned taps at 600 ms reach an alternation that a cross-feed at 300 ms cannot |
| Dual Mono Delay, Dual Digital | Dual Delay, the two times and the feedback pair unchanged |
| Circular Delays | Multitap, the three arrivals and the lap unchanged |
| Chorus, Flange | Modulation, re-cut onto voices, which is the sound ADR-0053 measured as the better of the two |
| Symphonic, Tri-Stereo | Modulation, re-cut from eight network lines to voices at falling depths |
| Dimension 1 to 4 | Modulation, the four depth-and-rate pairs the hardware's buttons select |
| Micropitch | Micropitch as Detune, nine cents apart |

**One figure did not travel and is not owed.** The core preset put its nine cents at 12 ms against 18 ms, and ADR-0053 measured that the offset is not what makes it wide, a level 1 ms carrier reaching -7.7 dB against the shipped preset's -7.8. What a few hundred milliseconds of offset is instead is a second take, which `DEAD-ENDS.md` retracts the narrow reading of, and the Micropitch panel carries both: Detune is the nine cents and Dual Wide and EVH are the offsets.


### The Delay front end is a chain over the stereo delay, and its taps are a grid

A front end is either a *chain over the core*, assembling the components it needs, or a *view of `Engine`*, composing parameter groups and resolving through the shared engine. The Delay is the first.

A view holds every group the shared resolve reads whether or not a panel offers one, which for the Delay would be five groups and forty parameters held at their defaults for the life of the instance. It also needs a rule enforced by a test, `no_delay_preset_needs_a_group_the_panel_hides`, because writing a parameter the host never registered trips a debug assertion in the wrapper rather than being ignored. `DEAD-ENDS.md` is why the Delay is not one.

So the Delay owns its parameters outright, holds no groups, and composes the delay, a ducker and an output stage. **Its taps are a grid, not a spine**, four taps with four controls each, laid out as the Modulation front end's voices are: `TapSpine`'s gains fall monotonically from unity and its pans are a fixed alternation, so "two hard-panned taps and a centre one with the first trimmed 3 dB" is not a point in that space, and a layout like it was reachable from a literal `Settings` and from no knob.

**The settings-to-delay mapping moved to `dsp-core`.** `controls::delay::DelaySetting` holds every setting a stereo delay has and applies them, and `Settings::apply_to` builds one and delegates. There are two callers now and there was nearly a second implementation, which is the drift `dsp-core/src/instrument/README.md` exists to prevent. It sits in `controls` rather than beside the component because applying it reaches sideways into `CharacterSpine`, and `effects` may not reach up into `controls`.

**A saved session keeps what its ids match.** The VST3 class id and the CLAP id are unchanged, because this is still the Delay, so the controls that survived keep their values and the rest arrive at their defaults. `Dual Mono Delay` and `Circulating Delay` did not come across, a front end with no network not being able to carry a network sound honestly; both still load in the Lab, which shows every family.

### Two lines and a tap grid are two plugins, not two halves of one

One panel held two independent times *and* a four-tap grid, which is how `StereoDelay` is in fact built, so the structure supports both at once and the project's own rule is one structure where one structure will do. The obstruction is specific rather than a matter of taste, and it is a property of the component: a tap's read position is per channel and its image is not, so two times make every tap arrive twice at one point in the image (`dsp-core/src/effects/stereo_delay/README.md`).

So **Dual Delay** owns two times, two offsets, two feedbacks and a cross-feed pair, with one tap, and **Multitap Delay** owns one time and the full six-field grid. **The split was already there in the presets before anyone proposed it:** of the delay family's named starting points, only the single-tap one unlinked the times, and both multi-tap layouts kept them linked. Nobody had written that rule down.

What each can now do that the shared panel could not: the Dual Delay can state an **asymmetric cross-feed**, which needed the core change in `dsp-core/src/effects/stereo_delay/README.md`, and can link the right feedback to the left by the ratio of the times, so two lines at different times decay at one rate. The Multitap can give each tap its **own sweep depth and phase**, and four taps a third of a turn apart at four depths is a tri-chorus, which one delay line otherwise cannot be. Those two grid rows exist only because the second time left.

The identities are new and disjoint, so a session mixed with the Delay still loads the Delay.

### Two tap engines, because widening one is what that split closed

A figure at one time *against* a figure at another is unreachable from either of those two. Opening one engine up to two times and eight taps meets the same obstruction, and growing the grid does not change it: more rows of positions that stop being positions is a worse grid, not a bigger one. So the Mega Delay holds **two tap engines** rather than one wider one: each a `StereoDelay` with its own time held across both its lines and its own four-tap grid, running in parallel from the same feed, neither hearing the other, with a per-engine level balancing them. Each grid is unambiguous in exactly the way the Multitap's is, because each engine is in exactly the Multitap's situation. **The thing that is new is the pair.**

`TapEngine` is the parameter group this rests on, in `../params/taps.rs` beside its resolve, and `../editor/taps.rs` draws it; both sit below `front/` so any panel reaches down for them. The Multitap nests it without an id prefix, so every control keeps the id it shipped with and saved patches still load; the Mega nests two with prefixes `a` and `b`. The resolve and the panel functions take one engine and are called once by the Multitap and twice by the Mega, so nothing is a second copy.

**This is a duplicated signal path, which the project treats as a last resort.** ADR-0029 asks a second path to point at a structural obstruction rather than a convenience. The obstruction here is the grid's and it is measured; the alternative is not a simpler plugin but a grid whose positions are not positions. **It is worth stating plainly that this is an argument from obstruction and not from preference.**

**The panel is wide rather than tall**: an engine is a box of two rows, the two stack, and everything the pair shares stands beside them. Showing both patterns at once is the cost the shape is paying, and `mega/README.md` has the measurement that settled which way round it goes.

**A preset here has to need both engines.** One that silences an engine, or sets the two alike, is a Multitap patch on a panel twice the size, which `every_preset_needs_both_engines` keeps out in the same spirit as the Dual Delay's `every_preset_actually_uses_both_lines`.

### The engine split is over times only, and a level is the switch a count was pretending to be

Three things on the two tap panels were controls that could not be used, or could say two contradictory things at once.

**The Count selector and the Level row** were two ways of saying one thing and could disagree: a count of two with the third tap at 80 % drew a knob that was set, lit and silent, and nothing resolved it, because the resolve read the count and the panel drew both. So **Level is the on switch** and there is no Count, decided by the one function above. A tap count is no longer something a preset can state; every preset's levels already agreed with its stated count, checked by a migration test before the field was removed.

**The Multitap's cross-feed** only moves the output when the two sides carry different signals, and that plugin is one line read four times. Measured dead everywhere except Stereo → Stereo below full Spread, and the one preset that set it sits at full Spread, where it is dead twice over. Removed rather than hidden: the resolve asks for `(0.0, 0.0)` and a test keeps the parameter id gone.

**The Mega's two medium boxes and two modulation boxes** came from applying the two-engine argument to the whole parameter group, where that argument is about *times*. So the split is over times, and over what a line does to its own repeats: two engines with their own time, offset, feedback, damping, diffusion, spread and grid, and *one* medium and *one* sweep between them. **Two engines through one tape machine is an ordinary patch; two tap grids on one time is not.** Damping and diffusion are per engine and sit in the engine's own box rather than in the Medium beside it, to say so. The case that decides it is `Near and Far`: a bright figure in front of a dark one is a damping cutoff, 11 kHz against 2.8, not a device.

**The spacing dials read one unit at a time.** A toggle above the row switches the whole row between multiples of the base time and milliseconds. It is a view select: it writes to `unit_state`, which is `#[persist]` rather than a parameter, so it is not automatable and cannot be a second way to set a time.

The Mega's panel went from 2212 points tall to 1646, and the two engines now sit side by side rather than stacked. Three of its presets carried a medium on engine B only, so the shared value is B's and now reaches A as well; `Near and Far` is the one where that is a real loss, and its character came down from 0.7 to 0.45 because both figures run through it.

**The Lab's early reflections are this pair.** The Lab drew a dual delay with a time a side, which is the pair with one tap a side, so its early stage became the two engines, one medium and one sweep, nested with the Mega's prefixes and drawn with its boxes. `lab/README.md` has what that cost.

**The Tremolo's cycle and the Micropitch's voices are groups for the same reason.** The Lab draws both, so `TremoloGroup` and `MicropitchGroup` sit in `../params/` and each plugin nests its own without a prefix, keeping every id it shipped with. Their boxes and pictures sit in `../editor/` beside the tap engine's, and all the panels that draw them draw them through those. What stays on the plugin is what a standalone effect needs around the group and an insert in a chain does not: the Tremolo's medium, and each one's mix and output gain.

### The channel menu says what arrives, and nothing else

Every delay panel carried a four-way menu answering three questions at once: sum the input, sum the output, keep the sides apart. Two of those are things the patch already decides. Measured one plugin at a time, by rendering the same impulse through every mode and taking the largest sample the output moves:

| Plugin | Mono → Mono against Mono → Stereo | Dual Mono against Stereo → Stereo |
| --- | --- | --- |
| Mono Delay | 0.000000, and 0.000021 with Jitter at full | 0.000000 |
| Multitap | live, and the pan row reaches it | 0.000000 |
| Mega | live, and the pan row reaches it | 0.000000 |
| Dual Delay | live, and nothing else reaches it | live, and cross-feed 0 reaches it |

The Mono Delay's two sides are one line at one time with no pans and no cross-feed, so summing its output is a no-op and the −93 dB figure is Jitter de-correlating the two lines' modulation by a hair. The tap delays have no cross-feed at all, so there is nothing for Dual Mono to isolate. **That leaves one position carrying its weight in a way nothing else reaches:** Mono → Mono on the Dual Delay, the only delay with no pan or width control.

So the menu is **Input: Mono or Stereo** and nothing else. Width is the patch's, through the tap delays' pans and Spread and the Dual Delay's two times and cross-feed pair. Independence is the patch's too: the two Dual Delay presets that wanted it say `cross_l: 0.0, cross_r: 0.0` in their own figures rather than relying on a mode to overrule a knob behind the user's back.

The engine's `Channels` keeps all four combinations. It is the vocabulary `dsp-measure` works in, and a measurement of one combination is not a measurement of another. **What narrowed is what a panel offers.**

A mode no longer moves a control the panel is showing: the Dual Delay's Cross L and Cross R were greyed out in Dual Mono, which is a dial that looks disabled for a reason living in a different box, and both are now always live. The Dual Delay lost its only way to sum the wet to mono in one move, which is the one real casualty and worth a Width control rather than a menu entry, because a width with two values is the problem this record is about.

### Output Mode is a lock on the send's levels, not a mode

A plugin on an aux send wants all of the wet, at unity, and none of the dry, and wants to stay there while presets are browsed. Every factory preset writes Mix, and the Reverb's and the Lab's also write a measured Out Gain, so browsing on a send kept undoing the send.

So the header carries **Output: Insert or Send**, beside Input. Send writes Mix to full, Out Gain to 0 dB and, on the Modulation, which has a Dry level and no Mix, Dry to nothing. While it holds, a factory or user preset loads around those controls and does not compare them, so a loaded name stays. Insert puts back what they were when Send was chosen.

**It is not a parameter.** ADR-0029 asks a mode to point at a second structure, and there is none: the signal path is the one Insert runs, at three settings. It is `#[persist]` state like the tap engines' unit toggle, saved with the session and invisible to automation, in `../params/output_mode.rs`.

**The knobs stay live.** Greying Mix while Send holds would be a dial that looks disabled for a reason living in another box, the fault the channel-menu record is about. A player who trims the send's level by hand is still on a send.

**No Dry anywhere else**, because Mix at full already silences it: the chain front ends blend `dry * (1 - mix)`, and the engine scales In -> Out by the same factor, so the Lab's In -> Out needs no lock. The Micropitch's blend is the component's own and follows the same law.

**Nine panels, not thirteen.** The reverbs, the delays, the Modulation and the Micropitch are send effects as often as insert effects. A tremolo, a phaser, a ring modulator and a compressor act on the signal itself, and on a send they would be a second copy of the track with the effect on it.

### Every front end reports zero latency, because that is what the chain costs

Zero is not a choice made here, it is what the signal path is. The dry is the raw input, copied and blended against the wet without ever being delayed; the limiter has no lookahead; the ring modulator is deliberately not oversampled; the Mega's block-delayed feedback share is feedback and not a delayed output. Nothing in the suite buffers the signal on its way through, so a host that compensates by nothing is compensating correctly.

`nice-plug` starts its own figure at zero and reports it over both APIs, so a front end that never calls `set_latency_samples` already tells a host the truth. `every_front_end_reports_the_latency_it_has` is what makes that a claim rather than a coincidence: the stub host records what a front end reports and the test holds every one of them at zero through a run with the parameters moving.

**Lookahead, an FFT stage or oversampling ends this.** Whoever adds one reports the figure, and the test is where they will find out they have to.
