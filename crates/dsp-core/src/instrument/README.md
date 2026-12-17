# instrument

One instrument assembled from the components, and what it can be set to. `engine` is the chain, `settings` is what that chain is set to, `presets` are named settings, `regions` names volumes in the space those settings span, and `tank/` and `spring_tank` are arrangements of parts around the network.

**This is the only tier allowed to name a particular instrument.** Everything below it would serve a different one unchanged, which is the dependency order ADR-0054 states and this folder is the exception that proves.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### Why the routing changes the decay of the whole

The network's gain is calibrated against its own loop length, so it delivers the requested T60 for signal that enters it once. Put the delay in front with its own feedback and the network is re-excited every delay period, so what a probe reads is the sum of two exponentials rather than one, and the longer of the two sets the tail. The same network asked for a 2 s decay reads

```text
    1.72 s   behind the delay alone
    2.12 s   in series
    2.52 s   with the delay muted and the send up
```

That is a property of the assembled chain and not of any component in it, which is why the chain has to live where `dsp-measure` can reach it.

### Three feeds, and why there is no fourth

The two sums the routing turns on are one line each:

```text
    delay_input  = fed * in_to_delay
    reverb_input = fed * in_to_reverb + delay_out * send
```

Series is `in_to_reverb = 0` with the send up, parallel is the send at zero with both input feeds up, and every blend between them is a position on three continuous controls rather than a mode.

A fourth feed, reverb back into the delay, closes a loop around both machines. The gain round that loop is the product of the delay's feedback, the network's per-pass gain, the send and the new feed, and nothing in this project bounds that product: the delay's own feedback is capped by `SAFE_FEEDBACK`, and the FDN's decay is calibrated from its loop length including its allpasses, with the derived state kept unreachable so it cannot fall out of step. A path outside both calibrations and inside both loops has no single place that bounds it. **The fourth feed is not refused because it would sound bad. It is refused because it needs its own stability story before it needs a knob.**

### Why freeze rounds the read positions

Infinite hold needs the energy in the network to neither grow nor decay, which the orthogonal mixing matrix already gives for free at unity gains. Two things stand in the way.

Setting the losses to unity instead of bypassing them cannot work: the per-pass decay gain is an exponential in each line's **own** loop length, so no single T60 makes all of them exactly 1.0 at once.

And a fractional read is an interpolation, which is a mild low-pass applied on *every* pass. Measured over a minute, a fractional `size` lost **5.82 dB** while an integer one drifted **+0.06 dB**, the prime delays making every read exact at integer sizes. Rounding the reads while frozen costs under a cent of pitch shift, once, and brings the drift to **-0.01 dB over a minute** at any size.

**The low-pass-per-interpolation fact is general and not about freeze:** any interpolating read in a feedback path darkens what passes through it, every pass.

### The emphasis pair cancels at DC and not at the top

Pre-emphasis lifts the top before the tank and de-emphasis cuts it back after, from one control, so the two shelves carry reciprocal gains. At DC the one-pole sits at unity and the pair cancels outright, and at zero tilt the chain is a wire. It is **not** flat at the top: a one-pole still passes a few per cent at Nyquist, so the two shelves go on interacting and the round trip measures about a tenth of a decibel out at full tilt. A decibel of tilt above a tank that stops at 4.5 kHz is not what anyone hears, so the control stays single and the cost is stated.

Where the lift sits is the second half of the control. It lands *before* the driver, so a bright transient hits the nonlinearity harder than its level alone would suggest, and the knob buries the tank's own hiss under the matching cut on the way out, which is the reason real circuits do it.

## Decisions

### A spring tank's lengths do not line up, and its decay is not a control

A real tank has two or three springs cut to lengths that are not simple ratios, so their mode series do not coincide and the tank does not ring on a pitch of its own. Three, Accutronics-style long-decay, scaled together by Size, which is the whole of what a bigger tank is.

There is no decay control. Decay here is a consequence of the lengths, the feedback and the damping, so a knob for it would be a control over something the tank already decides; a test says so, because the temptation to add one is real.


### The chain lives with the components, not with the plugin

`engine` is the chain: the delay, the two pre-delay lines, the network, and the shared output stage of micropitch, post filters, ducking and limiter, in that order, over plain slices. It is the one module in the crate allowed to know the order of the stages, and the crate header says so. The plugin keeps the parameters, the panel and the host contract.

With the core holding components and no assembly, nothing could measure what the instrument does, only what its pieces do one at a time. The gap has a shape worth naming: **the claims most likely to be wrong are precisely the ones about interaction.** Series and parallel are positions on five controls rather than a routing mode, so the routing table in the plugin's header was a set of assertions about the assembled chain that nothing could test, and the test guarding preset notes had to *forbid* measured figures rather than check them.

**Settings are made on the components, through accessors, not on a config struct.** A config covering every parameter of every component would be a second copy of all of them, kept in step by hand; `delay_mut` and `late_mut` hand out the pieces instead. What the engine owns is the routing: the order, the feeds, the levels, the gate's position.

**Levels are ramps the caller renders.** A host smooths its parameters its own way, and a block-linear approximation of that is audibly not the same thing on a moving fader, so the caller writes one value per sample into `levels_mut` and the engine reads them. `set_levels` fills them with a constant, which is what measurement wants.

Four of the engine's properties are tests rather than prose: that the feeds place the halves in series or parallel, that Late Level at zero is bit-comparable to a bare stereo delay, that muting the delay does not stop it feeding the network, and that a 37-sample block sounds like a 512-sample one. The last is what lets measurement capture at one block size and a host run at another.

### Three feeds decide the routing

For a long time only one control connected the two halves: Delay → Reverb. The other two connections existed as implicit gains of 1.0, and the one on the reverb's input is the interesting one, because it meant the network heard the dry signal whatever the send was set to. Turning the send up added the repeats on top rather than replacing the dry feed, so the two halves could not be put in a line at any setting. The instrument could do parallel and parallel-plus, and it was described as though it could do series.

So the two implicit gains are parameters, Input → Delay and Input → Reverb, smoothed like the levels and the send, and the arithmetic is above. No second signal path appears and nothing is duplicated, because the controls sit exactly where the code already summed.

**The feeds take the gated signal, not the dry one**, so a gate set Into Effects still applies to both halves. **They are inputs, and the levels remain outputs**: a feed decides what a half is given, a level decides what it returns. On a tail that is already ringing these are audibly different gestures, which is why they are not collapsed into one control per half.

Two controls become inert in a new way: with Input → Delay at zero the whole early column does nothing, and Delay → Reverb does nothing with it. Presets write the feeds, unlike the mutes and solos, because a preset chosen while the halves are in series would otherwise not be the preset.

The routing is pinned by extracting the two sums as free functions, `delay_input` and `reverb_input`, and stating the positions as a table in `the_feeds_place_the_halves_in_series_or_parallel`. Extraction is what makes the claim testable at all; it buys nothing else, and the functions are called from one place each.

### A preset describes the instrument, not the controls

A preset is `Settings`: one resolved description of the instrument, in the units the engine works in. `Settings::apply_to` puts it on an `Engine` and returns the routing, and the table of named presets lives in `presets`.

Two settings that resolve to the same figures are the same sound however they were reached: whether a 320 ms time was typed into the Short range or arrived as a dotted eighth at 112 BPM changes the control surface and nothing else. What a preset is *about* is the instrument, which is also what makes it measurable from a crate that knows nothing of hosts.

**The plugin resolves rather than applies.** `process` builds a `Settings` from its parameters each block, working out ranges, divisions and links where they belong, and then calls the same `apply_to`. There is one implementation of "settings to components", and the measured path and the played path are both that implementation. A second one is how the drift this exists to remove gets back in.

What stays with the parameters is what only a control surface needs: which range a time was typed into, whether a side was linked, which division a synced time came from. A resolved preset cannot be inverted back into those, since several ranges can express 320 ms and nothing in the figures says whether 250 ms was meant as a number or as a beat, so the plugin keeps them alongside as the annex that lets a preset write parameters back.

A preset is complete rather than sparse, because one that set only some settings would leave the rest wherever the last preset put them. The literals are written as `Settings::base()` plus overrides, which keeps the source short while the result stays whole.

`--bin presets` plays every named preset and reports its decay per band, its density and its mixing time. The first run found the decay control honest in the 2 kHz band and long by a fifth to a quarter in the bass, which is a property of the instrument that no measurement of a component could have shown.

### A preset note may quote a figure, and only one the preset is set to

Preset notes were once forbidden from carrying figures, and **the ban was right when it was written**: a preset was a pile of plugin parameters, nothing could play one, and two notes quoted mixing times that reproduce under no method available. A claim nobody can check is worse than no claim.

A preset being `Settings` removed the reason, because what a preset is set to is data. What stayed in the way was the fear of parsing prose, which is the wrong fear: **a note does not need to be understood, only scanned.** The preset that forced it is the dual-digital one, whose identity *is* its figures: 398 ms against 798 is the patch, and "a short side and a long one" throws away what the preset is for.

The test scans for `<number> <unit>` pairs and checks each against the settings in that unit: milliseconds against the delay times, pre-delay, sweep depth and the gate's envelope; hertz against the damping, the filters and the rates; per cent against the feedbacks, the levels and the macros; `x` against size and tap spacing. A figure in a unit nothing is stored in passes, and a bare number passes, because in prose it is a count rather than a claim. The tolerance is half a unit, so a note may round what it quotes and may not round it into a different figure: 797.5 ms may be written 798, and 399 fails.

**Measured figures are still not allowed.** A decay time, a mixing time or an echo density belongs in `dsp-measure` and `README.md`, which regenerate them. The distinction is between what a preset *is*, its settings, and what it *does*, which changes when the engine does.

The scan is deliberately simple and will miss things a reader would not: a note that says "two thirds of a beat" is unchecked, and so is one quoting a figure in a unit the settings do not use. That is the same trade the editor's layout scanner makes, a cheap check that fails loudly beating an exact one nobody maintains.

### A preset gives back the level it was given, and its output gain is the make-up

Every preset is written to a balance of zero: the A-weighted level leaving against the A-weighted level arriving, both halves sounding throughout, which is the figure the panel's own bar shows. A list whose entries jump in loudness cannot be auditioned, and a patch that arrives several decibels down reads as the wrong sound rather than as the wrong level. The reading is taken under steady noise at the preset's own mix, never wet alone: a wash at mix 1.0 reads quiet against the same wash blended under a dry that is still there.

**Zero is out of reach of the wet returns.** Mix is a linear crossfade, `dry * (1 - mix) + wet * mix`, and a return is decorrelated from the dry it is blended with, so the two add in power rather than in amplitude: a wet matching the input level sums to -3 dB at mix 0.5 and reads unity only at mix 0 or mix 1. Closing that gap needs a wet hotter than the dry, and `Reverb -> Out` and `Delay -> Out` stop at 100 %, where every reverb preset already sits. Measured, the uncompensated list ran -2.0 dB to -4.8 dB with one delay 2.6 dB over, the delay-leaning entries placed no better than the washes.

So **the make-up is each preset's own output gain**, and a preset does set that control. The figures are +2.0 to +4.8 dB with Circular Delays trimmed by 2.6, all well inside the control's -36 to +12 dB. What this costs is the one thing an output level was being kept clear of, a preset moving a knob set for the track; what it buys is the only reading a player takes before any other. The alternative considered was to let the crossfade's cost stand and ask only that the wet return match the input, which leaves the catalogue 2 to 3 dB under unity and which no dark long tail reaches anyway at 100 % return.

**A ducker is staged with its detector out of the way.** Breathing Room is a wash that is gone while you play, so steady noise holds it down for the whole capture and it reads 3.8 dB under unity by design. Its make-up is what the same patch needs un-ducked, which leaves the swell arriving no louder than the source that opened the gap for it. The measurement is honest and the patch is working; compensating for the difference would break the second to flatter the first.

`balance_db` in `dsp-measure` is the one definition of the reading and `--bin presets` is the column. The make-up figures are data in the table rather than prose, and `every_preset_gives_back_about_the_level_it_was_given` is what says they are still the right figures: a change to the mix law, to a wet return or to the tank's own gain fails there rather than in somebody's session.

### The union of the presets moves every setting, and the exemptions are structural

A control that nothing demonstrates is a control nobody finds. This list is the only documentation of the parameter space that a player reads, so a setting absent from every entry is one whose existence has to be guessed at from a knob. Measured against `Settings::base`, the union moves every setting the struct has bar thirteen, and each of the thirteen is unreachable rather than unloved.

Four have no control surface at all. `dsp-plugins/src/engine.rs` pins the tank's amplifier and its drive and takes the character in the loop, so a preset moving any of those three would describe a sound no front end can play. `freeze` holds whatever is in the tank and stops the input entering, and a preset is recalled into an empty tank, so one arriving frozen arrives silent: it is a performance control, as the mutes in `dsp-plugins/src/presets.rs` are.

The other nine are the tremolo, whole, with its three feeds and its return, and the detune interval. The engine runs both stages and the two engine-backed front ends hold them rather than draw them, each being a plugin of its own in this suite, so a preset asking for one loads as whatever the last preset left there. The detune a player hears comes from the Micropitch plugin's own table, which sets a figure per voice where this is one figure for the pair.

Six presets close the rest, written on the rule the four modulator demonstrators above were already written to: each makes one of those controls the whole character of a sound rather than a sweetener on it, because a control this easy to miss is only heard when it is the point. Keyhole is the Reverb's, and collapses the picture before the output collapses, which is the order that matters: at zero width every line shares a pan, so the two sides carry one signal and the fold is exact, where a wide tail folded sums two decorrelated signals and reads quiet by as much as it was wide. The other five are the Lab's, the widest panel and the only one in the suite that draws a gate. Two of them split one knob between them, Gated Plate taking the hard end of the gate-and-expander ratio and Threshold the soft end, because that is the one control a single preset cannot demonstrate.

Three tests hold it. `the_union_of_the_presets_leaves_no_setting_untouched` checks both directions, so an exemption that a preset starts moving fails as loudly as a setting nothing moves, and the list of thirteen cannot outlive its reasons. `the_probe_list_is_every_setting_the_struct_has` is the second: the probe list is written out by hand, Rust having no reflection, so its length is checked against `Settings::base`'s own pretty-printed form and a setting added to the struct fails there until somebody adds a probe. Without that, a new control would escape the coverage question by never being asked about. The third is each front end's `no_*_preset_needs_a_group_the_panel_hides`, which is the same question asked of a panel rather than of the catalogue: a preset is exempt from nothing just because the panel offering it cannot write it.

### The core's preset list is the network's reverb sounds

The list is what the **network** does. A circulating delay is a delay sound, so `Circulating Delay` left this list and ships as the Multitap Delay's `Circulating` preset; `Dual Mono Delay` came the other way, from a plugin that could not carry the tail it asked for, and ships as a Dual Delay preset. More generally, where a preset wanted both halves the tail is now the Reverb plugin placed after the delay in the host rather than a `late_level` inside one preset. **That is what makes a plugin suite a suite.**

The continuum's claim is unaffected and is now demonstrated from the other side: it was an FDN behaving like a multi-tap delay, and it is a multi-tap delay making the same sound. What makes it circulate rather than repeat is that every tap feeds the loop, so the recirculated signal is a different mixture on each pass and is re-placed in the image.

`Dual Mono Delay`'s feedback pair, 0.6 and 0.682 at 500 ms and 375 ms, turned out to be `0.6 ^ (375 / 500)` written down, which is what Link Feedback computes, so the preset states the rule rather than the number.

Two things got simpler. `Settings`'s levels no longer carry a delay-family preset with its delay silent, so a reader can take the list at face value, and a test no longer needs a comment explaining that a preset's family is deliberately not derivable from its levels. And the Lab's `LateGroup` and `EarlyGroup` keep their controls on their own merits rather than on one preset's needs.

### Freeze bypasses the loop's losses and rounds the read positions

Bypass the loop's three losses outright, and while frozen also stop the modulation and round every read position to an integer. Both halves of that are forced rather than chosen, for the reasons in the mathematics above, and freeze is nearly free because the mixing matrix is orthogonal and unity gains preserve the state's energy exactly.

### Decay is not an axis of a region, and the separation that earns the names is large

A plate at 1 s and a plate at 4 s are both plates, so `Coord` carries no decay axis and moving to a landmark never overwrites a decay the player has set. `regions.rs` carries why that follows from having one structure; what makes it affordable is that the remaining axes separate the names on their own. Measured at equal decay, Plex mixes in 452-572 ms against Chamber's 78-142, a factor of four or more, which is the measured reason that choosing between those two from a decay knob never worked.

Adjacent landmarks are the harder case and `--regions` now reports it honestly. Mixing time moves with where the modes happen to fall, so every figure is measured over five mode layouts and a pair is flagged only when it collides in most of them. Run against single layouts the same settings flag Chamber with Plate in one, Room with Hall in another and three pairs at once in a third (ADR-0012). Averaged, one collision survives at a time, and which pair it is has moved twice under changes aimed at zippering rather than at landmarks. R79 is what to do about it.
