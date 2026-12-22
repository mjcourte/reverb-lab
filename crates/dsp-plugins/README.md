# dsp-plugins

The BitShop plugins: thirteen VST3/CLAP front ends over one `dsp-core`. One crate, one build, one bundle, because `nice_export_clap!` and `nice_export_vst3!` each take one or more plugin types (ADR-0053).

The package is `dsp-plugins` and the bundle is `BitShop`, which `bundler.toml` at the workspace root decides. The first is the name a reader of the workspace meets, the second is the name a user reads in a plugins folder, and ADR-0055 says why they are two facts.

```powershell
cargo xtask bundle dsp-plugins --release   # target/bundled/BitShop.{vst3,clap}
cargo xtask bundle-universal dsp-plugins --release   # both macOS architectures in one
cargo xtask render [1886x1065]             # the Lab, to target/render/lab.png
cargo xtask render delay [1120x1140]       # any other panel, by name
```

## The thirteen

Each is a parameter set, a panel and an identity. The identities are permanent: a host finds a plugin inside a saved project by them, so a CLAP id or a VST3 class id is a promise, and renaming anything else here cannot touch one.

| Front end | CLAP id | Stands on | Parameters |
| --- | --- | --- | --- |
| Lab | `dev.bitshop.lab` | `Engine`, every column | all of them |
| Dual Delay | `dev.bitshop.delay` | `dsp_core::StereoDelay`, two lines, a ducker and an output stage | 32 |
| Mono Delay | `dev.bitshop.mono` | `dsp_core::StereoDelay`, one line and one read | 22 |
| Mega Delay | `dev.bitshop.mega` | Two `dsp_core::StereoDelay` engines in parallel | 10 + two engines |
| Multitap Delay | `dev.bitshop.multitap` | `dsp_core::StereoDelay`, one line and a four-tap grid | 50 |
| Reverb | `dev.bitshop.reverb` | `Engine`, opened dense | 37 over 7 groups |
| Flutter | `dev.bitshop.flutter` | `dsp_core::Compressor`, an oscillator inside the detector | 15 |
| Tremolo | `dev.bitshop.tremolo` | `dsp_core::Tremolo`, a `Character` block and a dry path | 15 |
| Micropitch | `dev.bitshop.micropitch` | `dsp_core::Micropitch` on a summed bus | 10 |
| Modulation | `dev.bitshop.modulation` | `dsp_core::StereoDelay` then `dsp_core::Phaser` | 32 |
| Phaser | `dev.bitshop.phaser` | `dsp_core::Phaser`, an allpass cascade | 12 |
| Spring | `dev.bitshop.spring` | `dsp_core::SpringTank` in an amplifier | 5 |
| Ring | `dev.bitshop.ring` | `dsp_core::RingMod`, one carrier on the gain | 10 |
| Character | `dev.bitshop.character` | A `Character` block, its medium's loss and a dry path | 4 |

Two are views of the chain and eleven are chains over core components, and each was placed by measurement rather than taste: `--bin flange` and `--bin micropitch` are ADR-0053's records, and `--bin phaser` is the one in `../dsp-core/src/effects/README.md` for the front end that carries two structures.

## The layout is a dependency order

`src/` is four tiers and the panel's own files, and the order below is the direction a `use` is allowed to point. Downwards is expected; upwards is a design question (ADR-0054, ADR-0055).

| Tier | Holds |
| --- | --- |
| `units.rs` | the host-facing choices, and how a typed value reads back |
| `params/` | the parameter groups a front end composes, and the Lab's whole set |
| `engine.rs` | the one resolve from parameters to `Settings`, and the render |
| `front/` | one module per exported plugin |

`editor`, `assets`, `background`, `help/` and `raster` are the panel's own, `presets` turns a resolved core preset into parameters, and `headless` draws any panel without a host. `suite.rs` sits below the tiers, holding the vendor name and the two allocation bounds, because all four reach for them: a range promises the bounds, the tempo clamp respects them, and `prepare` allocates against them. `lib.rs` re-exports the public types flat, so the tiers are a reading order for this crate and not a tax on `xtask`.

Three of these need their reason stated rather than inferred.

**A group is the unit a front end composes**, and `#[nested]` inlines its fields without prefixing their ids, so regrouping cannot change what a saved project reads back. A group no front end can own in part is doing half the job of being a group, which is what cut `TailGroup` out of `LateGroup`, on a failing test, and `EarlyMixGroup` out of `EarlyGroup`, on a design argument that ADR-0053 records as the thinner of the two.

**Nothing in `front/` is shared.** A front end that wants a control another one has reaches down for the group rather than across for the front end, and the sibling modules are a listing of what the suite exports rather than a hierarchy to read.

Each is a directory whose `mod.rs` is the folder's edge: it declares and re-exports, and is the one page to read to learn what the front end offers. Beside it sit `presets.rs`, `tests.rs` and whatever else the front end alone needs: `help.rs` where it shows a control no other plugin does, `voices.rs` for the Micropitch, `sweep.rs` for the Modulation. The work itself sits in `params.rs` for the controls and the resolve, `plugin.rs` for what the host loads and what it does to a block, and `panel.rs` for the panel and the editor that opens it. The Lab has no `panel.rs`, drawing the editor's own layout. The Lab's and the Reverb's preset modules hold no table, these two playing the core's own presets rather than a list of their own, but they are still where the two decisions about them live: which presets are this panel's, and which of its groups a load may write.

**Hover text sits beside the control it explains.** `help/` holds one table per component: the ducker, the output stage, the delay line, the tap grid, the network, the feed matrix. A control that one plugin alone shows is explained in that plugin's own `front/<name>/help.rs`. The lookup searches every table in turn, so a name belongs to one table only, which `no_parameter_is_explained_twice` holds.

## What this crate does not decide

Not the order of the stages: that is `dsp_core::Engine`, whose header carries the diagram, and it lives there so that what a preset does can be measured through the path it describes (`../dsp-core/src/instrument/README.md`). Not what a setting means to a component either, which the same page covers. What is left here is the write-back that turns a resolved preset into parameters, which writes a time as a typed figure with sync off because nothing in a figure says whether it was meant as a beat.

**Each folder carries its own `README.md`**: `src/editor/` for the panels and the widgets, `src/front/` for the suite and a page per front end. The decisions below are the ones about the files at the root of `src/`, which have no folder of their own.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### A rate limit and a fixed time fail in opposite directions

A fixed-time smoother covers the whole distance in `T` whatever the distance, so its per-block step is

```text
    jump * dt / T
```

proportional to the jump. Its worst case therefore grows with the worst input, which is exactly backwards for a guarantee. A rate limit steps `r * dt` whatever the jump, so its worst case is fixed and a small move arrives early instead of being stretched to fill `T`.

The two cross over, and the crossing is measured rather than argued. `Linear(200 ms)` reads 1.67 % of output RMS on a 0.02 nudge and 20.52 % on a 0.35 jump, against 8.95 % and 15.77 % for one axis a second; `Linear(50 ms)` runs 5.48 % to 65.05 % across the same four. **Fixed time is better on the smallest moves and worse on everything larger**, and it spends its whole time on every move however small, where a rate limit lets a 0.02 nudge arrive in 19 ms.

### A normalised value names a figure only while its range stands

A parameter's internal form is a position in a range, so the figure it denotes moves whenever the range does. The delay time range went from 1.2 to 2 seconds during this project, which takes the same stored 0.5 from 600 ms to 1000 ms with no sign that anything happened. A stored figure has to be the figure.

### One range and one name for the output level

Thirteen plugins end with the same control, so it comes from one builder, `params::output_gain_param`. Linear gain between -36 dB and +12 dB, skewed so the travel is even in decibels, named `Out Gain` everywhere including the two that compose `OutputGroup`, and smoothed logarithmically because a control in decibels does not move evenly in a linear ramp. Eleven of them used to state a bare 0 to 2 ratio instead, which is the same knob in units nobody mixes in, and a suite whose plugins disagree about what the output knob means has to be learned twice. One name also means one help entry: `help/output.rs` explains the control once.

Two consequences, both deliberate. The knob no longer reaches silence, since -36 dB is quiet rather than off, which is what the Lab and the Reverb already did and what leaves Mix as the control that means none of this. And a saved session comes back at the gain it was saved at, because a host stores plain values and so do the user banks; what moves is where that gain sits on an automation curve, the normalised mapping being new.

### Why one help table per component rather than one per plugin

The suite registers 197 control names and 78 of them appear in more than one plugin, so a complete table per plugin would be 274 entries for 197 facts. One table for everything is the other extreme, and it hid two entries that were wrong for most of the plugins drawing them. Per component is the partition where each fact is stated once and belongs to the thing it is about.

## Decisions

### A panic silences the plugin that raised it, until the host activates it again

Silence rather than the dry signal, because the panic can leave the buffer half written, and lasting because the state behind it was abandoned in the middle of a block. The host is told it was an error, so a test that plays a block still fails on a real panic instead of passing on silence. Only `process` is contained: a panic in `activate`, `reset` or the editor is not caught here. Code in `src/containment.rs`.

### A sample that is not finite is taken out on the way in, and a block that still goes bad resets the plugin

A feedback path never loses a NaN, so one from the plugin upstream stays until the host activates the plugin again, which a player meets as a channel that died. Taken out of the input it costs one sample and the tail rings on. An overflow inside is different: the state already holds it, so the block is silenced and reported as an error, and `reset` costs the tail. It is reported rather than hidden because the same check would otherwise turn an unstable filter into quiet, and no test would see it. A delay can report twice, the second time when the overflow comes back as an echo.

### The control surface has three tiers, and promotion is a trim

"Public" means two different things, and conflating them is how a design ends up with four hundred knobs. One axis is Rust visibility; the other is whether a human is meant to touch it. Most of the interesting controls here are `pub` in `dsp-core` while being firmly internal to the instrument, and the density macro only works if that distinction is structural rather than a convention someone has to remember. So: three tiers, by **who writes a value** rather than by who can see it.

| Tier | Who writes it | Where it lives |
| --- | --- | --- |
| 1. Public | the user, via host automation | plugin parameters |
| 2. Internal | the macros | `pub` in `dsp-core`, absent from the plugin |
| 3. Derived | computed from the other two | private fields, no setter at all |

Tier 2 is the set the density macro drives, line count, scatter, per-line diffusion, input diffusion, pan spread, modulation depth, and `DensitySpine::apply_to` is the complete list, with no other path by which a macro reaches the network.

**Tier 2's complement is the mechanism behind the decay-independence rule**, not a coincidence: decay, damping, size, topology and per-line pan are structural setters no macro touches, which is why `Region::apply_to` can move you to Plate without disturbing a decay you already chose.

Tier 3 has no setter in any API, because setting it directly would let the network fall out of calibration: the per-line primes, the diffuser delays derived from them, `loop_length`, the per-line `gain`, the pan gains, and the matrix entries. `loop_length` and `gain` are the pair that matter, decay calibration being a derived consequence of the loop *including* its allpasses, and **both of the bugs this project has hit there** (a zero-gain allpass still charging its delay; `prepare` discarding input diffusion) **were derived state getting out of step with its inputs.** Keeping them unreachable is what makes the single `recompute_gains` path trustworthy.

The rule the tiers encode is **expose the generators, not the elements**: `O(1)` controls that *produce* the per-line values, with per-line override as an escape hatch rather than as the interface.

One hazard, stated plainly: `set_line_pan` is a tier-2 setter in name but not in effect, because `set_pan_spread` regenerates every line's pan, so a per-line override is silently lost if a macro runs afterwards. The ordering rule is *macro first, overrides second*, it is documented on `set_pan_spread` itself, and it is the single place where two tiers collide.

Two things sit on no tier at all. The **region readout** is a computed string, not a value; making it a parameter would imply it is automatable and editable, which it is not. The **reverb modulation rate** is a hardcoded 0.7 Hz inside `DensitySpine::apply_to`: not user-facing, not macro-driven, not derived from anything, and flagged here rather than left silent. Per-line pan and per-line time stay in tier 2 regardless of what the editor grows into, sixteen of anything needs a canvas, not a parameter list.

### Density is rate-limited here, by rate and not by time

With the two quantisations gone from the diffuser chain, what remains of the density macro's zippering is ordinary per-block parameter motion. **A sweep is the wrong case to size it against.** The tall steps come from a *jump*, a knob release or a typed value or a preset recall, where the control moves a tenth of its axis or more between one block and the next. Unsmoothed, four jumps inside one line-count band measure 99 % to 285 % of output RMS at the boundary they land on.

So the front end carries the density the engine currently has and moves it towards the parameter by at most `DENSITY_SLEW_PER_SEC`, one full axis a second, each block. `reset` discards it so the next block takes the parameter whole. The arithmetic that makes a rate the right shape, and the figures against a fixed time, are in the mathematics above.

**It lives here, not in `dsp-core`.** `DensitySpine` is a pure function of one number and has to stay one: a smoother inside it would make what a preset *means* depend on what was playing before it, and `--bin presets` could no longer play a preset by resolving its `Settings`.

Worst boundary falls between six- and thirtyfold on a jump, and a nudge of 0.02 arrives in 19 ms. A preset recall that moves density far now glides rather than cuts, which for this control reads as a morph. The editor's knob shows the parameter rather than the limited value, so during a long glide the panel is ahead of the sound: deliberate, because the knob is where the control *is*, and it means the two genuinely disagree for up to a second.

A jump across a line-count boundary is unaffected, because the count change restarts lines from zero state and the network needs most of a T60 to re-settle. **The limiter changes when that happens and not how loud it is.** That is why the jumps this was sized against all sit inside one band.

### A user preset is plain values in the player's own folder

Presets are JSON files under the platform's per-user data directory, `%LOCALAPPDATA%\BitShop\presets\<plugin>\` and its macOS and XDG equivalents, one folder per front end, because the plugins share a binary and a bundle but not a parameter set.

The factory presets stay a table in the source, which is right for presets that ship: they are reviewed, measured and versioned with the code, and no use at all to a player who wants to keep the sound they just made.

**A file stores plain values**, each written as the shortest text that reads back as the same number, for the reason in the mathematics above. A preset is then a statement about the instrument, 350 milliseconds, rather than about a range that may not survive.

**A preset carries every parameter the front end owns**, held groups included, and an id the file does not carry is set to its **default** rather than left alone, because a preset that leaves anything where the last one put it sounds different depending on what was tried before it. The Reverb's `param_map` is deliberately smaller than what the plugin owns, holding the network shape and the gate in *held* groups invisible to the host, so the map is not the list.

**Held parameters are written straight to the parameter rather than through the host. This is not an optimisation.** The wrapper resolves a parameter to a host hash through the map the plugin exposed; a held parameter is not in it, so `raw_set_parameter_normalized` takes an unknown-parameter branch that is a debug assertion and otherwise does nothing. Sent through the host, a held parameter is dropped in silence, and in a release build the only symptom is a preset that recalls everything except the settings nobody can see. Their smoothers are woken by hand for the same reason `wake_held_smoothers` exists.

The store is in `dsp-plugins`, not `dsp-core`: the core has no dependencies at all and knows nothing about parameters or files, and this is entirely about both.

**One widget serves every front end**, a button that opens a panel rather than a row of controls: four hundred points of header is affordable for the Lab and not for the Spring, which is five hundred points wide in total.

Saving over a name is editing a preset, so there is no Edit control. Deleting asks once, because it is the only action in the panel that the panel cannot undo.
