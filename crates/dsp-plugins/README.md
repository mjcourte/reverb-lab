# dsp-plugins

The BitShop plugins: thirteen VST3/CLAP front ends over one `dsp-core`. One crate, one build,
one bundle, because `nice_export_clap!` and `nice_export_vst3!` each take one or more plugin
types (ADR-0053).

The package is `dsp-plugins` and the bundle is `BitShop`, which `bundler.toml` at the
workspace root decides. The first is the name a reader of the workspace meets, the second is
the name a user reads in a plugins folder, and ADR-0055 says why they are two facts.

```powershell
cargo xtask bundle dsp-plugins --release   # target/bundled/BitShop.{vst3,clap}
cargo xtask bundle-universal dsp-plugins --release   # both macOS architectures in one
cargo xtask render [reverb] [1672x1080]    # the Lab's columns, without a host
cargo xtask render delay [1120x1140]       # a front end's own panel
```

## The thirteen

Each is a parameter set, a panel and an identity. The identities are permanent: a host finds
a plugin inside a saved project by them, so a CLAP id or a VST3 class id is a promise, and
renaming anything else here cannot touch one.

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

Two are views of the chain and eleven are chains over core components, and each was placed
by measurement rather than taste: `--bin flange`, `--bin micropitch` and R73 are ADR-0053's
records, and `--bin phaser` is the one in `../dsp-core/src/effects/README.md` for the front
end that carries two structures.

## The layout is a dependency order

`src/` is four tiers and the panel's own files, and the order below is the direction a `use`
is allowed to point. Downwards is expected; upwards is a design question (ADR-0054,
ADR-0055).

| Tier | Holds |
| --- | --- |
| `units.rs` | the host-facing choices, and how a typed value reads back |
| `params.rs` | the parameter groups a front end composes, and the Lab's whole set |
| `engine.rs` | the one resolve from parameters to `Settings`, and the render |
| `front/` | one module per exported plugin |

`editor`, `assets`, `background`, `help/` and `raster` are the panel's own, `presets` turns a
resolved core preset into parameters, and `headless` draws any panel without a host (R48).
`MAX_DELAY_SECS` and `MAX_PREDELAY_MS` sit at the root because all four tiers reach for them:
a range promises them, the tempo clamp respects them, and `prepare` allocates against them.
`lib.rs` re-exports the public types flat, so the tiers are a reading order for this crate and
not a tax on `xtask`.

Three of these need their reason stated rather than inferred.

**A group is the unit a front end composes**, and `#[nested]` inlines its fields without
prefixing their ids, so regrouping cannot change what a saved project reads back. A group no
front end can own in part is doing half the job of being a group — which is what cut
`TailGroup` out of `LateGroup`, on a failing test, and `EarlyMixGroup` out of `EarlyGroup`,
on a design argument that ADR-0053 records as the thinner of the two.

**Nothing in `front/` is shared.** A front end that wants a control another one has reaches
down for the group rather than across for the front end, and the sibling modules are a
listing of what the suite exports rather than a hierarchy to read.

Each is a directory of `mod.rs`, `presets.rs` and `tests.rs`, plus whatever else it alone
needs: `help.rs` where it shows a control no other plugin does, `voices.rs` for the
Micropitch, `sweep.rs` for the Modulation. The Lab and the Reverb were single files until
they had presets and tests worth separating; their preset
modules hold no table, because these two play the core's own presets rather than a list of
their own, but they are still where the two decisions about them live: which presets are
this panel's, and which of its groups a load may write.

**Hover text sits beside the control it explains.** `help/` holds one table per component: the ducker, the output stage, the delay line, the tap grid, the network, the feed matrix. A control that one plugin alone shows is explained in that plugin's own `front/<name>/help.rs`. The lookup searches every table in turn, so a name belongs to one table only, and `no_parameter_is_explained_twice` is what holds that. One table for all thirteen plugins is what this replaces: the suite registers 197 control names and 78 of them appear in more than one plugin, so a complete table per plugin would be 274 entries for 197 facts, while one table for everything hid the two mistakes below. `GateGroup`, `TremGroup`'s sends and the tap spine have no panel that offers them; their text sits with the component regardless, because the groups do.

Two entries were wrong for most of the plugins that drew them. `Delay Input` was the Lab's input-focus knob and the four delay plugins' Mono/Stereo menu under one name, so four panels explained a knob they do not have; the menu is now `Input`, which is what those panels already labelled it, and the id is untouched so saved sessions keep their values. `Delay Feedback` described the Dual Delay's left line and its link to every plugin with feedback, the Mono Delay included, which has one line and nothing to link it to.

## What this crate does not decide

Not the order of the stages: that is `dsp_core::Engine`, whose header carries the diagram,
and it lives there so that what a preset does can be measured through the path it describes
(`../dsp-core/src/instrument/README.md`, R53). Not what a setting means to a component
either, which the same page covers. What is left here is the range, the divisions and the
link flags a resolved preset cannot carry — `presets::Surface` — and the write-back that
turns one into parameters.

**Each folder carries its own `README.md`**: `src/editor/` for the panels and the widgets,
`src/front/` for the suite and a page per front end. The decisions below are the ones about
the files at the root of `src/`, which have no folder of their own.

## Decisions

### The control surface has three tiers, and promotion is a trim

"Public" means two different things, and conflating them is how a design ends up with four
hundred knobs. One axis is Rust visibility; the other is whether a human is meant to touch
it. Most of the interesting controls here are `pub` in `dsp-core` while being firmly internal
to the instrument, and the density macro only works if that distinction is structural rather
than a convention someone has to remember. So: three tiers, by **who writes a value** rather
than by who can see it.

| Tier | Who writes it | Where it lives |
| --- | --- | --- |
| 1. Public | the user, via host automation | plugin parameters |
| 2. Internal | the macros | `pub` in `dsp-core`, absent from the plugin |
| 3. Derived | computed from the other two | private fields, no setter at all |

Tier 2 is the set the density macro drives — line count, scatter, per-line diffusion, input
diffusion, pan spread, modulation depth — and `DensitySpine::apply_to` is the complete list,
with no other path by which a macro reaches the network.

**Tier 2's complement is the mechanism behind the decay-independence rule**, not a
coincidence: decay, damping, size, topology and per-line pan are structural setters no macro
touches, which is why `Region::apply_to` can move you to Plate without disturbing a decay you
already chose.

Tier 3 has no setter in any API, because setting it directly would let the network fall out of
calibration: the per-line primes, the diffuser delays derived from them, `loop_length`, the
per-line `gain`, the pan gains, and the matrix entries. `loop_length` and `gain` are the pair
that matter — decay calibration is a derived consequence of the loop *including* its allpasses,
and **both of the bugs this project has hit there** (a zero-gain allpass still charging its
delay; `prepare` discarding input diffusion) **were derived state getting out of step with its
inputs.** Keeping them unreachable is what makes the single `recompute_gains` path trustworthy.

**Exposing the per-line elements** was the alternative. For 16 lines that is the matrix at 256,
pan at 16, time at 16, character at 48 and modulation at 64: about 400 values. VST3 can carry
them and no host UI can present them, and more to the point nobody tunes 400 values by ear. The
rule that replaces it is **expose the generators, not the elements** — `O(1)` controls that
*produce* the per-line values, with per-line override as an escape hatch rather than as the
interface.

**Promoting tier 2 as absolute values** when an editor arrives is rejected in advance: an
absolute value means the macro either stops working or silently fights the control. When the six
become visible they should be **bipolar trims added to what the macro computes**, which keeps
the macro primary and still makes "Plate, but less diffuse" expressible.

One hazard, stated plainly: `set_line_pan` is a tier-2 setter in name but not in effect, because
`set_pan_spread` regenerates every line's pan, so a per-line override is silently lost if a macro
runs afterwards. The ordering rule is *macro first, overrides second*, it is documented on
`set_pan_spread` itself, and it is the single place where two tiers collide.

Two things sit on no tier at all. The **region readout** is a computed string, not a value;
making it a parameter would imply it is automatable and editable, which it is not. The **reverb
modulation rate** is a hardcoded 0.7 Hz inside `DensitySpine::apply_to`: not user-facing, not
macro-driven, not derived from anything, and flagged here rather than left silent. Per-line pan
and per-line time stay in tier 2 regardless of what the editor grows into — sixteen of anything
needs a canvas, not a parameter list.

### Density is rate-limited here, by rate and not by time

With the two quantisations gone from the diffuser chain, what remains of the density macro's
zippering is ordinary per-block parameter motion. **A sweep turns out to be the wrong case to
size it against.** The tall steps come from a *jump* — a knob release, a typed value, a preset
recall — where the control moves a tenth of its axis or more between one block and the next.
Unsmoothed, four jumps inside one line-count band measure 99 % to 285 % of output RMS at the
boundary they land on.

So the front end carries the density the engine currently has and moves it towards the parameter
by at most `DENSITY_SLEW_PER_SEC` — one full axis a second — each block. `reset` discards it so
the next block takes the parameter whole.

**It lives here, not in `dsp-core`.** `DensitySpine` is a pure function of one number and has to
stay one: a smoother inside it would make what a preset *means* depend on what was playing before
it, and `--bin presets` could no longer play a preset by resolving its `Settings`.

Three alternatives were rejected, two of them on measurement.

**`SmoothingStyle::Linear(ms)` on the parameter**, which nice-plug already offers. A fixed time
makes the per-block step proportional to the jump, so the guarantee weakens exactly where the
problem is worst: `Linear(200 ms)` measures 1.67 % on a 0.02 nudge and 20.52 % on a 0.35 jump,
against 8.95 % and 15.77 % for one axis a second; `Linear(50 ms)` runs from 5.48 % to 65.05 %
across the same four. **Fixed time is better than a rate limit on the smallest moves and worse on
everything larger**, and it spends its whole time on every move however small, where a rate limit
lets a nudge arrive in 19 ms.

**Per-sample smoothing** is not available: the spine resolves six structural settings, two of
which reallocate nothing but do rebuild per-line timing and the decay calibration. That is block
work by construction.

**A slower limit** measures better — half an axis a second runs 5.52 % to 6.62 % across the same
jumps — and takes 699 ms to cross a third of the axis. One a second was taken as the point where
a nudge still reads as immediate.

Worst boundary falls between six- and thirtyfold on a jump, and a nudge of 0.02 arrives in 19 ms.
A preset recall that moves density far now glides rather than cuts; for this control that reads as
a morph. The editor's knob shows the parameter, not the limited value, so during a long glide the
panel is ahead of the sound — deliberate, because the knob is where the control *is*, but it means
the two genuinely disagree for up to a second.

A jump across a line-count boundary is unaffected, because the count change restarts lines from
zero state and the network needs most of a T60 to re-settle. **The limiter changes when that
happens and not how loud it is.** That is why the jumps this was sized against all sit inside one
band: measured across a boundary, the figures are the line count's and not the limiter's, and they
move non-monotonically with the limit, which is how the first attempt at this measurement gave
821 % for the *fastest* smoothing.

### A user preset is plain values in the player's own folder

Presets are JSON files under the platform's per-user data directory —
`%LOCALAPPDATA%\BitShop\presets\<plugin>\` and its macOS and XDG equivalents — one folder per
front end, because the plugins share a binary and a bundle but not a parameter set.

The factory presets are a table in the source, which is right for presets that ship: they are
reviewed, measured and versioned with the code. It is no use at all to a player who wants to keep
the sound they just made. Three things had to be decided first, and **each had an obvious answer
that was wrong.**

**Where the files go.** The obvious place is beside the `.vst3`, which is where a good deal of
plugin documentation still says to put them. On Windows the usual install path is under Program
Files, which is not writable by the DAW, so every save would fail for most players on the platform
most of them use. The two formats also install to different places from one build, so "beside the
plugin" is not even one location.

**What a stored value is.** Parameters are normalised internally, and storing the normalised value
is one less conversion. But a normalised value only means something against the range it was taken
from, and ranges change: the delay time range went from 1.2 to 2 seconds during this project, which
would have moved every preset saved before it **without any sign that anything had happened.** So a
file stores **plain** values, each written as the shortest text that reads back as the same number.
A preset is then a statement about the instrument — 350 milliseconds — rather than about a range
that may not survive.

**Which parameters a preset holds.** The natural answer is the plugin's `param_map`, which is what
the host sees and what the wrapper's own state serialisation uses. The Reverb's `param_map` is
deliberately smaller than what the plugin owns: it holds the network shape and the gate in *held*
groups, invisible to the host, because a parameter no panel draws is one the player cannot see but
the host could still automate. So a preset carries **every** parameter the front end owns, held
groups included, and an id the file does not carry is set to its **default** rather than left alone
— a preset that leaves anything where the last one put it sounds different depending on what you
tried before it.

**Held parameters are written straight to the parameter rather than through the host. This is not
an optimisation.** The wrapper resolves a parameter to a host hash through the map the plugin
exposed; a held parameter is not in it, so `raw_set_parameter_normalized` takes an
unknown-parameter branch that is a debug assertion and otherwise does nothing. Sent through the
host, a held parameter is dropped in silence, and in a release build the only symptom is a preset
that recalls everything except the settings nobody can see. Their smoothers are woken by hand for
the same reason `wake_held_smoothers` exists.

The store is in `dsp-plugins`, not `dsp-core`: the core has no dependencies at all and knows
nothing about parameters or files, and this is entirely about both.

**One widget serves every front end.** Drawn as a row of controls it came to four hundred points
of header, which the Lab can afford and the Spring — five hundred points wide in total — cannot,
so it is one button that opens a panel. Eleven copies of a preset picker is how the Reverb's
factory picker came to compare against a snapshot taken a frame too early and show nothing for
weeks; there is no per-plugin behaviour here to justify a second copy.

The JSON is written and read by hand rather than through `serde`, which is already in the tree.
The format is a flat map of string to number with three header fields, the reader takes what it
recognises and ignores the rest, and a derive would have brought a schema to keep in step with no
parsing problem to solve.

Saving over a name is editing a preset, so there is no Edit control. Deleting asks once, because
it is the only action in the panel that the panel cannot undo.
