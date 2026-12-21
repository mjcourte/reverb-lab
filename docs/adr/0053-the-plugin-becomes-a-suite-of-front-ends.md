# ADR-0053: The plugin becomes several plugins over one core, and a preset belongs to one of them

**Status** Accepted · **Superseded in part by** [ADR-0077](0077-a-plugin-offers-every-preset-it-plays-the-same-as-its-home.md) (a preset belongs to one front end, and is offered by every one that plays it the same) · **Date** 2026-12-14 · **Amended** 2026-12-17 (the re-cut is complete and the core list holds only the two engine-backed front ends' presets, as two functions rather than a `Family` tag read at the panel; the Delay is a chain over components, not a view of `Engine`; the tremolo, the detuner and the tap spine left `Engine`, no panel having drawn them; whether a control is demonstrated is now asked of each panel's own parameters; see the Addendum) · 2026-12-14 (the phaser record, now in [`dsp-core/src/effects/README.md`](../../crates/dsp-core/src/effects/README.md), builds the Modulation front end over the core rather than the network, and says why the plan below could not reach a phaser; a front end is a chain over the core, not a view of `Engine`, which the title now reflects; the Delay front end is built, at fifty-two parameters over five groups; the Reverb front end is built, at thirty-seven over seven, and the suite is renamed BitShop) · **Supersedes** ADR-0047, whose record this replaced

## Context

ADR-0047 was asked for this and refused
it. Dogfooding wanted the plugin to become several; that record made an application a
*view* instead — one binary, one parameter set, nothing removed, a view choosing which
columns are on screen and which preset families the menu offers. It gave three reasons, and
they have to be answered rather than reversed.

**"Density walking from a delay to a wash is not something that can happen across a product
boundary."** This turns out not to be true of the split being proposed. `DensitySpine::apply_to`
takes `&mut Fdn`, and its own test is `the_ends_are_a_delay_and_a_cloud`: the walk from a
delay to a wash happens entirely inside the network. It never crossed the boundary between
`StereoDelay` and `Fdn`, so a plugin carrying the FDN carries the whole axis and ADR-0028 is
untouched. The argument was about a boundary the split does not draw.

**"It multiplies what has to be kept true: three host contracts, three sets of saved
state, three identities."** Partly true, and cheaper than it reads. `nice_export_clap!` and
`nice_export_vst3!` both take `($($plugin_ty:ty),+)` — one or more plugin types from one
library — so this is one crate, one bundle, one build, and the macro already refuses
duplicate plugin IDs. What genuinely multiplies is identities and saved state, and that cost
stands.

**"It would make the central claim unfalsifiable in the only place it is actually tested,
which is somebody turning one knob."** This stands in part. Density remains one knob walking
delay to cloud inside the reverb, so the claim stays falsifiable where it is made. What stops
being one instrument is `StereoDelay` in front of `Fdn`, and the relationship between those
two is no longer something a user can discover by turning something.

What ADR-0047 did not have is two findings.

The first is play-testing. The feed matrix that R90 built — a row of source-to-destination
gains for routing between the modules — is not pleasant to use, and the host already does
routing maturely. The matrix is triangular, so it holds no loops a host chain cannot express;
what a host needs a bus for is one source feeding two destinations at independent gains.

The second is the thing ADR-0047 could not fix with a view, and did not notice. A view hides
controls. It cannot **re-express** them. Reaching a chorus means setting a delay's time in
milliseconds, or the network's size, density, line count and ring count — and a chorus is
asked for in rate, depth, voices and spread. No choice of which columns to show turns one
set into the other. That is a control-surface problem, and the unit that can solve it is a
parameter set of its own.

## Decision

**One crate exports several plugins over one `dsp-core`.** Delay, Reverb, Tremolo,
Micropitch and Modulation, each a front end with its own parameter set, its own identity and
its own editor. Not forks: one engine, one measure crate, one bundle.

Dynamics goes with both Delay and Reverb, since it is keyed on the input and acts on the
whole wet and has no position in a chain. The gate goes with Reverb only, at the end. The
feed matrix and the signal-path row go, along with the tremolo feeds and `send`.

**A preset belongs to a front end.** Today it does not: `presets::all()` is one flat list of
22, tagged with a `Family` that is deliberately a property of the *sound* rather than of any
product — ADR-0047 made it so, and ADR-0028 is why. Ownership is then a filter applied at the
view. Three changes make it real:

* **The front end owns a list, not a filter.** Presets stay in `dsp-core`, grouped per
  front end, because ADR-0045's reason for putting them there was that `--bin presets` can
  load and play one. Measurability is worth keeping whatever the packaging is, so ownership
  becomes a module per front end rather than a tag read at the view.
* **A preset carries its surface.** `Surface::for_name(preset.name)` matches on a string and
  no test guards it, so renaming a preset in the core silently drops it to the default range
  and link flags — wrong controls, no failure. Folding the surface into the preset literal
  ends that whole class of fault.
* **Done: a preset carries a permanent id.** `PresetId` replaced the match on display
  names, exhaustively, so a rewording cannot change a preset's controls and adding one is a
  compile error until its surface is decided. The surface itself stays in `dsp-plugins`,
  because a tempo division is not a fact about the sound (ADR-0045).

* **A test holds the ownership.** Each front end's presets may only set parameters that front
  end has. Without it, "belongs to" is a comment.

Whether `Family` still earns its place once it is not doing the filtering is left open and
should be decided rather than allowed to rot.

**A front end is a chain over `dsp-core`, not necessarily a view of `Engine`.** Tremolo and
Micropitch each assemble the primitives they need and nothing else, because `Engine` is one
particular chain and those two are not positions in it: the detuner sits on its summed wet bus
and the tremolo is an insert before the delay, so a view of `Engine` would carry an FDN that
neither uses. `dsp_core::Micropitch` and `dsp_core::Tremolo` are components that take a
sample pair, which is how `--bin cents` and `--bin trem` already drive them. Delay and Reverb
remain views of `Engine`, because the chain is what they are. This is what makes "one engine"
the wrong unit for the suite and `dsp-core` the right one — ADR-0045's measurability holds
either way, since a preset is settings the measure crate can load whichever chain plays it.

**The Modulation front end is backed by the network, not by the stereo delay.** R73 measured
the network's chorus at six voices and 21 cents against the delay's one-a-side and 12.5, so a
front end built on the delay would ship the weaker of the two sounds it is named for. Its
controls are macros over size, density, line count, ring count and modulation depth.

That leaves three presets without an obvious home, and this record does not place them:

* **Flange stays with the delay, because the network cannot reach it.** `--bin flange`
  measures a comb's coherence and the delay it implies. The preset scores 0.983 at 3.00 ms;
  the network's best case — one line at minimum size — scores 0.697 at **13.87 ms**, which is
  72 Hz between notches against 333 Hz, a resonator rather than a flange. It is not a tuning
  problem: `Fdn::set_size` clamps size to a floor of 0.25, and asking for 0.10 or 0.01 returns
  the same row to the digit. Density only makes it worse, each line being another comb that
  does not agree. So the boundary is measured from both sides — chorus is a position on the
  density axis, flange is a property of a short delay — and **Chorus** is the one of the pair
  that has somewhere to go.
* **Micropitch** spanned three products as written — `delay_ms` at 12 and 18 ms, which is the
  stereo delay; `micropitch_mix` at 1.0, the component; and a `mix` of 0.45 across the pair —
  and is the clearest case of why presets are re-cut rather than re-tagged. `--bin micropitch`
  settles the cut. Inside `Engine` the detuner is on the summed wet bus and cannot be fed by
  the input at all, which the measurement shows as -232.9 dB with nothing carrying it; but a
  front end over core primitives needs no carrier, so that stops being an obstruction. What is
  left is the question of flavour, and the 12/18 ms offset is not the effect: a level 1 ms
  carrier reaches -7.7 dB of width against the shipped preset's -7.8. So the detune is the
  preset and the offset is a delay's, and the two go to their own front ends.

## Evidence, and what it says against the Modulation front end

R73 asked whether a multi-voice chorus is already a position on the density axis, and
ADR-0047 named it as what would settle whether a modulation application has a reason to exist
beyond a filtered preset list. It has since been measured, and the answer was yes.

```
  setting                                        n   first   last   spread
  Chorus preset (the stereo delay)               1    19.5   19.5     12.5
  network: size 0.25, density 0.15, depth 1.5    6    10.2   32.9     21.0
  network: size 0.25, density 0.15, no sweep     6    10.2   35.9      1.0
```

The network reaches a chorus, and a better one than the delay does: six voices against one a
side, 21 cents of spread against 12.5. **Symphonic** and **Tri-Stereo** already exist as
presets at that point, the latter with four rings at full separation over eight lines and a
test holding four voices in the first 12 ms.

So the honest reading is that R73 answered ADR-0047's open question **in ADR-0047's favour**:
a filtered preset list did reach it. The case for a Modulation front end rests on the control
surface and not on capability, and this record should not be read as claiming otherwise.

Two consequences of that follow immediately, and neither is obvious:

* A Modulation front end is **FDN-backed, not delay-backed**. `Symphonic` and `Tri-Stereo`
  both set `input_to_delay: 0.0`; `Chorus`, `Flange` and `Micropitch` set `late_level: 0.0`.
  The modulation family is split across both engines today, and the better-measuring half is
  the network. A front end that assumes it is a stereo delay would ship the weaker chorus.
* "Tri-stereo needs three lines" is not what the measurement found. Three groups are not
  reachable at all — rings are 1, 2, 4 or 8 and the group count must divide the line count —
  and the shipped answer is four rings over eight lines.

## Done: the Delay front end, and what building it moved

Built, exported and checked: `dev.reverb-lab.delay`, fifty-two parameters over five groups —
the delay's thirty, the continuum's seven, the tail's five, the dynamics' four and the
output's six. It holds the other twenty-six at their defaults and shows none of them.

It is a **view of `Engine`**, not a chain over the core, and `Circulating Delay` is why: that
preset runs entirely on the FDN at eight lines and a ping-pong ring with the stereo delay
silent, so a front end built on `StereoDelay` could not play it. Three of the four shipped
front ends are now views of the engine and two are chains over the core, each placed by
evidence rather than by taste.

Building it moved the group boundary twice, both times because a preset said so rather than
because the design did. `no_delay_preset_needs_a_group_the_panel_hides` found five settings
that Delay-family presets need from groups the first plan hid — `Dual Mono Delay` wants ring
separation, `Tape Echo` wants the send, and `Circulating Delay` wants no pre-delay, one
injection point and no modulation. Each would have loaded quietly wrong. So the send went to
the delay, where it belongs — it is taken from the delay ahead of its own level, which is the
one row of the matrix a DAW chain cannot express, and it therefore outlives the matrix this
record deletes — and `TailGroup` split out of `LateGroup`, leaving six genuinely interior
controls behind.

The general rule that fell out: **a group no front end can own in part is doing half the job
of being a group**, and the boundary belongs where composition puts it, not where the signal
chain does. `LateGroup` was drawn around "everything behind the delay", which is a fact about
the chain, and it had to be cut twice before it matched what anything actually composes.

A front end may only write parameters the host registered, so `Preset::apply` is split per
group and each front end calls the writers for the groups it composes. That is not a
precaution: `GuiContext::raw_set_parameter_normalized` matches the pointer against the
registered set and its `None` arm is a debug assertion, checked in the wrapper rather than
assumed.

## Consequences

**The export is verified, not assumed.** `nice_export_clap!(BitShopLab, BitShopTremolo)`
and its VST3 twin compile, and both identities and both names are present in the built
bundles. Tremolo is the first front end and was chosen to test the record rather than to be
easy: it is a chain over `dsp_core::Tremolo` with six parameters and no engine at all.

**Circulating Delay stays with the delay, on intent rather than engine.** It runs entirely on
the network, so the Delay front end must expose the controls it varies — density, size,
decay, tone and late level — or the preset loads unadjustable. Those were owed anyway:
ADR-0028 makes Density the control that walks delay to cloud, so a Delay front end without
it would deny the central claim. Its line count and ring topology are left open, being the
network's own detail. The consequence is that Delay is a view of `Engine` and not a stereo
delay with extras.

**Presets must be re-cut, not re-tagged.** `Chorus` sets `delay_ms`, `mix` and `late_level`
together; those land in different products. Each front end needs its own cut of what it owns.

**Saved state and identity multiply**, as ADR-0047 said. Five plugin IDs and five VST3 class
IDs, five sets of host automation, and a project that used the single plugin has no upgrade
path to the suite. Nothing here solves that and it should not be pretended otherwise.

**The relationship between delay and reverb stops being demonstrable.** ADR-0028's claim lives
on inside the network, where Density still walks it. What a user can no longer find by turning
something is that the delay in front and the network behind are the same kind of object.

**Most of R90 is deleted** — the feed matrix, the tremolo feeds, `send`, and the signal-path
row. That work is three days old. It was undone by play-testing, which is the right thing to
be undone by.

**`--bin chain` stops measuring one instrument**, because there is no longer one. It measures
whatever each front end assembles, and the per-front-end preset bins follow the same split.

## Alternatives rejected

**Stay with views, as ADR-0047 decided.** It answers the hiding problem and cannot answer the
re-expression one: no choice of visible columns turns size, density, lines and rings into rate,
depth, voices and spread. That is the argument that moved, and nothing else in ADR-0047 has
been shown wrong.

**Separate crates per plugin.** Rejected because the export macros already take several plugin
types from one library, so this would buy nothing and cost a shared `dsp-core` version, a
shared measure crate and one bundle.

**Keep the feed matrix alongside the suite.** Rejected: it is the thing the play-testing
rejected, and a host chain expresses everything a triangular matrix can, short of one source
feeding two destinations at independent gains, which is a bus.

**Split plex-delay out as its own front end.** Not now. Plex is a position on Density inside
the network, so the reverb front end reaches it the way it always did, and there is no
play-testing saying its controls are wrong the way there is for chorus. It earns a front end
when that evidence exists, and not before.

## Done: the Reverb front end, and a group boundary that moved without being pushed

The Reverb is the Delay seen from the other end of the one axis: same network, same resolve,
same engine, opened dense instead of at the identity. Thirty-seven parameters over seven
groups — the continuum's seven, the tail's five, the network's six, the gate's seven, the
dynamics' four, the output's six and the early stage's two — with the delay's own controls,
the tremolo, the feed matrix and the detuner held.

"No full delay controls" means no times, divisions, taps, feedback or character. The early
reflections are the network's, which is what walking density down gives you, and that is the
central claim of ADR-0028 being cashed in rather than worked around.

What it does keep is `EarlyMixGroup`: how loud the early stage is and how hard it drives the
tail. Those two were split out of `EarlyGroup` for this panel, and the honest record is that
the split was **not** forced the way `TailGroup`'s was. The reverb presets were checked
first, on the expectation that they would demand it, and they do not: `Settings::default`
already has the early stage silent and the network up, so every reverb preset restates those
two rather than changing them, and a Reverb panel that hid them would have loaded all seven
correctly.

So `EarlyMixGroup` exists for the control surface alone — a reverb with no say in how much
early reflection it has is missing a control — and that is a thinner reason than a failing
test. It is recorded as thinner. The general rule from the `TailGroup` split still holds and
is unaffected: a group no front end can own in part is doing half the job of being a group.
This is the first time that boundary has moved on a design argument rather than on evidence,
and the distinction is worth keeping visible, because the two are not equally strong.

## Addendum, 2026-12-17: what finishing the re-cut found

Four parts of this record read as done and were not, and the gap between them is one thing: the plan
was written when there was one instrument, and nothing was re-scoped when there were thirteen.

**The re-cut happened and the originals stayed.** Eighteen of the core list's forty-one presets were
delay or modulation sounds, re-cut into the panels that own them, and still sitting in `dsp-core`
under a family no front end offered. `front/README.md` now carries the table of where each one went;
the only figure that did not travel is the Micropitch preset's 12 and 18 ms offset, which this
record already measured as not the effect. `every_family_has_somewhere_to_start` was asserting that
the delay and modulation families were non-empty, which is a test guarding a door nobody walks
through.

**Ownership is a function, not a tag.** This record asked for "a module per front end rather than a
tag read at the view" and only the first half was done. The core list is now `presets::reverb` and
`presets::lab`, so a preset is in one list or the other by construction, and `Family` is gone. A tag
was also the thing ADR-0047 forbade being read this way, a family being a property of the sound.

**The Delay is a chain, and the Reverb is the last view that holds groups.** The entry above says
Delay and Reverb remain views of `Engine`; the Delay has since moved, and
`dsp-plugins/src/front/DEAD-ENDS.md` closes the view for it on a count of five hidden groups and
forty parameters. The Reverb still holds eight groups and forty-one parameters after this work,
which is the same argument with worse figures, and is not decided here.

**A stage with no panel does not belong in the chain.** `Engine` ran a tremolo, a detuner and a tap
spine while each shipped as a plugin of its own under this record. Holding their parameter groups
needed `wake_held_smoothers` and an unsafe call per parameter, and its absence shipped the Reverb
silent at every Mix setting. All three left, and `dsp-core/src/instrument/DEAD-ENDS.md` has the
figures.

**The demonstration rule was asked of the wrong thing.** "A control nothing demonstrates is a
control nobody finds" was checked against `dsp_core::Settings` over the whole catalogue, which
passed, and asked of each panel's own `param_map` against its own presets, which fails: the Reverb
draws ten controls no preset of its reaches and the Lab eighteen. Each panel's page names its gap,
and the check runs both ways so a filled gap leaves the list.
