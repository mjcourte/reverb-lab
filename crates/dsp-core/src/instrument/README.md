# instrument

One instrument assembled from the components. `engine` is the chain, `settings` is what that chain is set to, `presets` are named settings, `regions` names volumes in the space those settings span, and `tank/` and `spring_tank` are arrangements of parts around the network.

**This is the only tier allowed to name a particular instrument.** Everything below it would serve a different one unchanged, which is the dependency order ADR-0054 states and this folder is the exception that proves.

**It is one instrument of thirteen, not the suite.** The Lab and the Reverb are views of `engine`; the other eleven front ends are chains over the components below, each assembling what it needs and holding no engine (ADR-0053). Two things follow and both used to be the other way round. A stage belongs in `engine` only if one of those two panels draws it, which is why the tremolo, the detuner and the tap spine left (`DEAD-ENDS.md`). And `settings` is those two panels' parameter space rather than the player's, so the question of whether every control is demonstrated by some preset is asked of each panel's own controls in `dsp-plugins`, where there is reflection to ask it with.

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

### The feeds only run forward, so the matrix has no stability question

Each stage's input is a sum over what is ahead of it, with a level per term:

```text
    pitch  = in * in_to_pitch
    delay  = in * in_to_delay  + pitch * pitch_to_delay
    reverb = in * in_to_reverb + pitch * pitch_to_reverb + delay * send
    trem   = in * in_to_trem   + pitch * pitch_to_trem   + delay * delay_to_trem + reverb * late_to_trem
```

Series is `in_to_reverb = 0` with the send up, parallel is the send at zero with both input feeds up, and every blend between them is a position on continuous controls rather than a mode.

Order the stages and every term points one way, so no product of feeds ever comes back to where it started. The only loops are inside the stages, and each bounds its own: the delays' feedback at `SAFE_FEEDBACK`, the network's decay by calibration. **A send matrix therefore needs no normalising sum to be stable.** The Mega's cross sends do, because two lines that feed each other are a loop.

What is left is level. There are sixteen routes from in to out, each stage being on a route or off it, so every cell up is loud. `--bin chain`, noise for 4 s and then silence, the tail read against the last second of the noise:

```text
                                               gain    0-1 s    3-4 s     7-8 s
  delays and network, all feeds up            7.9 dB    -4.7    -66.0    -141.3 dB
  every cell up, inserts as wires            20.3 dB    -5.1    -66.4    -141.7 dB
  every cell up, inserts at their defaults   14.9 dB    -4.5    -65.2    -140.6 dB
  delays and network, feedback at its cap    15.5 dB     0.0     -2.7      -4.6 dB
  every cell up, feedback at its cap         27.6 dB     0.0     -2.8      -4.7 dB
```

**The tail falls at the rate it fell without the matrix**, at both feedbacks, so the cells added level and no loop. The level is the output gain's and the limiter's to deal with.

A feed backwards, reverb into the delay, is the thing this argument does not cover. It closes a loop around both machines whose gain is the product of the delay's feedback, the network's per-pass gain, the send and the new feed. The delay's feedback is capped alone and the network's decay is calibrated alone, so a path outside both and inside both loops has no single place that bounds it. **It is not refused because it would sound bad. It is refused because it needs its own stability story before it needs a knob.**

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

`engine` is the chain: the two early delays, the two pre-delay lines, the network, and the shared output stage of post filters, ducking and limiter, in that order, over plain slices. It is the one module in the crate allowed to know the order of the stages, and the crate header says so. The plugin keeps the parameters, the panel and the host contract.

With the core holding components and no assembly, nothing could measure what the instrument does, only what its pieces do one at a time. The gap has a shape worth naming: **the claims most likely to be wrong are precisely the ones about interaction.** Series and parallel are positions on five controls rather than a routing mode, so the routing table in the plugin's header was a set of assertions about the assembled chain that nothing could test, and the test guarding preset notes had to *forbid* measured figures rather than check them.

**Settings are made on the components, through accessors, not on a config struct.** A config covering every parameter of every component would be a second copy of all of them, kept in step by hand; `delays_mut` and `late_mut` hand out the pieces instead. What the engine owns is the routing: the order, the feeds and the levels.

**Levels are ramps the caller renders.** A host smooths its parameters its own way, and a block-linear approximation of that is audibly not the same thing on a moving fader, so the caller writes one value per sample into `levels_mut` and the engine reads them. `set_levels` fills them with a constant, which is what measurement wants.

Four of the engine's properties are tests rather than prose: that the feeds place the halves in series or parallel, that Late Level at zero is bit-comparable to a bare stereo delay, that muting the delay does not stop it feeding the network, and that a 37-sample block sounds like a 512-sample one. The last is what lets measurement capture at one block size and a host run at another.

### The early stage is two delays, A and B

The Lab's early reflections are to be the Mega's two tap engines, so the stage is a `DelayPair` (`../effects/stereo_delay/README.md`) and `Settings` holds one `DelaySetting` for each. Both read the one delay feed, and what reaches the rest of the chain is `A * early_a + B * early_b`, two level ramps ahead of the send and of the early level. Ahead of both on purpose: the send and the early level are the stage's, and the balance between the two delays is not.

`early_b` defaults to zero, so a caller that never mentions the second delay hears one, at the figures it heard before B existed. The cost is that B always runs, on the Reverb as well, whose early stage is silent anyway. A delay whose level is zero could be skipped, but the cross exchange means B can still be feeding A, so skipping it is a decision about the pair and not about a level.

### The feeds decide the routing, not a mode

For a long time only one control connected the two halves: Delay → Reverb. The other two connections existed as implicit gains of 1.0, and the one on the reverb's input is the interesting one, because it meant the network heard the dry signal whatever the send was set to. Turning the send up added the repeats on top rather than replacing the dry feed, so the two halves could not be put in a line at any setting. The instrument could do parallel and parallel-plus, and it was described as though it could do series.

So the two implicit gains are parameters, Input → Delay and Input → Reverb, smoothed like the levels and the send, and the arithmetic is above. The cells around the two inserts came later and follow the same rule. No second signal path appears and nothing is duplicated, because the controls sit exactly where the code already summed.

**They are inputs, and the levels remain outputs**: a feed decides what a half is given, a level decides what it returns. On a tail that is already ringing these are audibly different gestures, which is why they are not collapsed into one control per half.

Two controls become inert in a new way: with Input → Delay at zero the whole early column does nothing, and Delay → Reverb does nothing with it. Presets write the feeds, unlike the mutes and solos, because a preset chosen while the halves are in series would otherwise not be the preset.

The routing is pinned by extracting the two sums as free functions, `delay_input` and `reverb_input`, and stating the positions as a table in `the_feeds_place_the_halves_in_series_or_parallel`. Extraction is what makes the claim testable at all; it buys nothing else, and the functions are called from one place each.

### Mono is what the stages hear, and the dry stays as it arrived

A mono input is summed only into the buffer the pitch voices, the delays, the reverb and the tremolo read. The dry at the output, and the key the gate and the ducker follow, are the input as it arrived. So Mono says what is fed in, not what the player hears of their own signal: a stereo source on a mono-in patch keeps its image in the dry while the wet is centred.

The engine once summed the input in place, so the dry came out mono too. That had nothing behind it but where the sum happened to be written, and it parted the engine from the Mega, which always kept its dry stereo. The Lab cannot offer a Mega preset that plays differently from the Mega (ADR-0077), so the engine moved to the Mega's meaning. A side effect is that an overflowing input no longer becomes infinite in the dry at once: it now reaches the stages first, which is how a reset that left the network's side-path diffusers full came to light, and `reset_clears_the_side_as_well` holds that.

### A preset describes the instrument, not the controls

A preset is `Settings`: one resolved description of the instrument, in the units the engine works in. `Settings::apply_to` puts it on an `Engine` and returns the routing, and the table of named presets lives in `presets`.

Two settings that resolve to the same figures are the same sound however they were reached: whether a 320 ms time was typed into the Short range or arrived as a dotted eighth at 112 BPM changes only the control surface. What a preset is *about* is the instrument, which is also what makes it measurable from a crate that knows nothing of hosts.

**The plugin resolves rather than applies.** `process` builds a `Settings` from its parameters each block, working out ranges, divisions and links where they belong, and then calls the same `apply_to`. There is one implementation of "settings to components", and the measured path and the played path are both that implementation. A second one is how the drift this exists to remove gets back in.

What stays with the parameters is what only a control surface needs, such as which division a synced time came from. A resolved preset cannot be inverted back into that, since nothing in the figures says whether 250 ms was meant as a number or as a beat. The plugin once kept an annex per preset for the range, the divisions and the link flags of the old dual delay; the tap engines have one band of times and no links, so a preset writes back as typed times with sync off and the annex is gone.

A preset is complete rather than sparse, because one that set only some settings would leave the rest wherever the last preset put them. The literals are written as `Settings::base()` plus overrides, which keeps the source short while the result stays whole.

**A preset routes signal only where it is heard.** A feed that is up but not on a path from the input to the output changes no sample. On the Lab's grid it still reads as routing, though, and a player tracing why a stage sounds as it does finds a feed into a stage and nothing coming out. So every feed that is up has to be *live* (`Levels::live_feed`), and with the early stage out of circuit both engine levels are down too. `Settings::base()` starts the delay closed at both ends for the same reason. The catalogue once fed the delay in almost every preset that never used it; clearing those feeds changed no preset by a single bit, which is the evidence they were dead. `no_preset_routes_signal_where_it_is_not_heard` holds the rule.

**A preset shapes a modulator only where it has depth.** An LFO at no depth moves nothing, so its rate, shape, skew, bias, jitter and phase offsets stay at their defaults, and that includes a tap's phase, which is where the tap reads the early sweep. `sides` used to move the quarter turn onto B's tap whether or not there was a sweep. `no_preset_shapes_a_modulator_at_no_depth` holds this rule, and the same bit-for-bit check showed that it too changed no preset.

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

So **the make-up is each preset's own output gain**, and a preset does set that control. The figures are +2.0 to +5.0 dB with Circular Delays trimmed by 2.6, all well inside the control's -36 to +12 dB. What this costs is the one thing an output level was being kept clear of, a preset moving a knob set for the track; what it buys is the only reading a player takes before any other. The alternative considered was to let the crossfade's cost stand and ask only that the wet return match the input, which leaves the catalogue 2 to 3 dB under unity and which no dark long tail reaches anyway at 100 % return.

**A ducker is staged with its detector out of the way.** Breathing Room is a wash that is gone while you play, so steady noise holds it down for the whole capture and it reads 3.8 dB under unity by design. Its make-up is what the same patch needs un-ducked, which leaves the swell arriving no louder than the source that opened the gap for it. The measurement is honest and the patch is working; compensating for the difference would break the second to flatter the first.

`balance_db` in `dsp-measure` is the one definition of the reading and `--bin presets` is the column. The make-up figures are data in the table rather than prose, and `every_preset_gives_back_about_the_level_it_was_given` is what says they are still the right figures: a change to the mix law, to a wet return or to the tank's own gain fails there rather than in somebody's session.

### Whether a control is demonstrated is a question for the panel, not for `Settings`

A control that nothing demonstrates is a control nobody finds, and a menu is the only documentation of the parameter space a player reads. That claim is right and it was being asked in the wrong place: of `Settings` against the whole catalogue, which passed while neither actual menu demonstrated the controls it drew. The delay and modulation presets moved several of the settings that satisfied it, and no panel ever offered those presets.

It also cost more than it bought. Rust has no reflection, so the probes were a hand-written list of every field, with a second test comparing that list's length against `Settings::base`'s own pretty-printed form so a new field could not escape by never being asked about. Thirteen exemptions sat beside it in prose, nine of them the tremolo and the detune interval, which were exempt only because the engine ran two stages no panel drew.

So the question moved to where the controls are. `dsp-plugins` walks `param_map`, which is the reflection this crate lacks, and each front end's `every_control_is_either_a_presets_business_or_declared_exempt` asks whether any of its own presets puts each of its own controls somewhere other than its default. **Asked that way it fails**, which is the finding: the Reverb draws a ducking column and a modulation shape row that none of its thirteen presets reaches, and the Lab draws eighteen such controls. Each panel names its gap in its own page, and a gap that gets filled fails the test until it leaves the list.

What is left here is narrower and genuinely structural: three settings no parameter anywhere carries, because `dsp-plugins/src/engine.rs` pins the tank's amplifier, its drive and the character's position in the loop, so a preset moving any of them would describe a sound no front end can play. `freeze` is the fourth and is a performance control, a preset being recalled into an empty tank so one arriving frozen arrives silent, as the mutes in `dsp-plugins/src/presets.rs` are. The Lab's `no_lab_preset_asks_for_a_setting_no_parameter_carries` holds the first three.

Six presets were written to close the old list's gaps and they stay, written on the rule the modulator demonstrators were: each makes one easily-missed control the whole character of a sound rather than a sweetener on it. Keyhole is the Reverb's, and collapses the picture before the output collapses, which is the order that matters: at zero width every line shares a pan, so the two sides carry one signal and the fold is exact, where a wide tail folded sums two decorrelated signals and reads quiet by as much as it was wide. Gated Plate is the Reverb's too, a tail and a gate with nothing in front of either. The rest are the Lab's. Gated Plate and Threshold split one knob between them, the hard end of the gate-and-expander ratio and the soft end, because that is the one control a single preset cannot demonstrate, and the two panels that draw the gate now hold one end each: each panel has a patch that moves all six of the group, and neither reaches both ends of the ratio on its own. **That is a gap and not a decision**, and the thing that closes it is a second gate patch on whichever panel is asked to carry both.

### The engine runs no stage that no panel draws

A tremolo, a detuner and a tap spine once sat in the chain while no front end drew any of the three. The Lab and the Reverb *held* them, which is not free: a held group is absent from `param_map`, so a wrapper never wakes its smoothers and they read zero however the parameter reads (`DEAD-ENDS.md`). All three left.

### The pitch and the tremolo are back, because the Lab draws them

The rule above is about panels, and the Lab draws both. They are inserts at the two ends of the chain, and where each one sits is the decision. **Pitch first** gives detuned repeats and a detuned send. **Tremolo last** can pulse the dry, the repeats, the tail or any mixture of them.

**What that gives up** is a pulsing signal going *into* the delay or the network, which is a different sound: the repeats then pulse against the tremolo's own cycle and null at half a period (`DEAD-ENDS.md`, `--bin trem`). A player reaches it by putting the Tremolo plugin ahead in the host.

Neither costs the Reverb anything. Every one of their cells defaults to zero, an insert nothing feeds is stepped over once its tail is out, and `an_insert_nothing_feeds_is_not_in_the_path` holds the rest of the chain to the last bit. So a front end that does not draw them says nothing about them and holds no group for them, which is what the first attempt got wrong.

**The early pair is stepped over too, but only until something feeds it.** An insert is dropped again once its tail is out, because it has a length after which the tail is surely gone. The pair is a loop, and a loop at its feedback cap has none, so the engine drops only a pair nothing has fed since it was last cleared, whose lines are known to be empty. That covers the Reverb, which draws no early stage and feeds it nothing. `an_early_pair_nothing_has_fed_wakes_as_if_it_had_been_running` holds the moment it wakes to the last bit.

The voices run fully wet, the dry being a cell of the matrix rather than a blend inside the insert, so `PitchSetting` has no mix. Both settings live beside their components, and the two plugins configure through the same ones.

### The Cascade's loop and the Voicing's voices are controls of Late, not stages

The Lab draws both, in boxes under Late Reflections, so by the rule above they belong here. They are controls of the network and not stages beside it. The loop acts on the network's own feedback, and the voices are heard only through the network, which is the Voicing's rule. A stage would be a row and a column of the matrix, its ramps, its feeds and its place in the path, about 2.4k lines the last time one was added, for two things that never take a feed of their own. Each is one component in `controls/`, `TailLoop` and `PartialVoices`, which its own plugin plays too, so there is one copy of the per-stride glue.

**The voices hear what the driver hands the network and enter after it.** Heard there, they follow whatever the matrix sends into Late and nothing else, so with the network unfed they have nothing to sound (`the_late_voices_hear_only_what_the_network_is_fed`). Added after the driver, a sine reaches the network clean rather than clipped with the rest.

**No Pan and no Input mode.** The voices are one side added to both, so they start centred. The network then places a held sine by its pitch, 10 to 14 dB either way (`../../../dsp-plugins/src/front/voicing/README.md`), so a pan would not hold. Width and the Spread LFO are what move them. The Voicing's two rooms are what make its Pan hold, and the Lab has one network.

**Strides from the engine's start, not the host's block.** With either engaged the network runs in pieces cut at every 64th sample counted from the start, and each component judges there, so a 37-sample block plays what a 512 one does, to the sample (`the_late_loop_and_voices_fall_on_the_same_samples_at_any_block_size`). The exception is Length's bells. The network glides and redesigns them once a call, and a call ends at the host's block as well as at a stride, so a lengthened tail differs between block sizes by up to 6e-4 on a 0.2 tone (`lengthened_bells_hear_a_block_boundary_only_faintly`). With both off the network runs over the whole block as it did before either existed, and every front end's output is unchanged to the bit.

**Off, they cost nothing; engaged, about 0.7 to 0.8 µs a sample.** From `cargo xtask bench core -- engine/` on an i7-11700, the default chain is 886 ns a sample with both off, against 919 before either existed. Lengthened it is 1657, fed back as well 1655, and with three voice rows up 1599. Most of that is the detector and the network run in 64-sample pieces.

**Their presets stay at home.** Neither plugin's presets play bit-identically here, the Cascade's network and the Voicing's rooms being their own, so under ADR-0077 the Lab does not offer them.

### The core's preset list is the network's reverb sounds

The list is what the **network** does. A circulating delay is a delay sound, so `Circulating Delay` left this list and ships as the Multitap Delay's `Circulating` preset; `Dual Mono Delay` came the other way, from a plugin that could not carry the tail it asked for, and ships as a Dual Delay preset. More generally, where a preset wanted both halves the tail is now the Reverb plugin placed after the delay in the host rather than a `late_level` inside one preset. **That is what makes a plugin suite a suite.**

The continuum's claim is unaffected and is now demonstrated from the other side: it was an FDN behaving like a multi-tap delay, and it is a multi-tap delay making the same sound. What makes it circulate rather than repeat is that every tap feeds the loop, so the recirculated signal is a different mixture on each pass and is re-placed in the image.

`Dual Mono Delay`'s feedback pair, 0.6 and 0.682 at 500 ms and 375 ms, turned out to be `0.6 ^ (375 / 500)` written down, which is what Link Feedback computes, so the preset states the rule rather than the number.

The list is now two functions, `reverb` and `lab`, and a preset is in one of them. ADR-0053 asked for that and only half of it was done: the sounds were re-cut into the panels that own them and the originals stayed behind, tagged with a family nothing offered, kept honest by the full test battery and played by `--bin presets`. A tag read at the panel was also the thing ADR-0047 forbade, a family being a property of the sound rather than of a product. The Lab's `LateGroup` and `EarlyGroup` keep their controls on their own merits rather than on one preset's needs.

### Freeze bypasses the loop's losses and rounds the read positions

Bypass the loop's three losses outright, and while frozen also stop the modulation and round every read position to an integer. Both halves of that are forced rather than chosen, for the reasons in the mathematics above, and freeze is nearly free because the mixing matrix is orthogonal and unity gains preserve the state's energy exactly.

### Decay is not an axis of a region, and the separation that earns the names is large

A plate at 1 s and a plate at 4 s are both plates, so `Coord` carries no decay axis and moving to a landmark never overwrites a decay the player has set. `regions.rs` carries why that follows from having one structure; what makes it affordable is that the remaining axes separate the names on their own. Measured at equal decay, Plex mixes in 452-572 ms against Chamber's 78-142, a factor of four or more, which is the measured reason that choosing between those two from a decay knob never worked.

Adjacent landmarks are the harder case and `--regions` now reports it honestly. Mixing time moves with where the modes happen to fall, so every figure is measured over five mode layouts and a pair is flagged only when it collides in most of them. Run against single layouts the same settings flag Chamber with Plate in one, Room with Hall in another and three pairs at once in a third (ADR-0012). Averaged, one collision survives at a time, and which pair it is has moved three times under changes aimed at zippering and at the stereo field rather than at landmarks. R79 is what to do about it.
