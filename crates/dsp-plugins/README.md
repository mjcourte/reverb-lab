# dsp-plugins

The BitShop plugins: six VST3/CLAP front ends over one `dsp-core`. One crate, one build,
one bundle, because `nice_export_clap!` and `nice_export_vst3!` each take one or more plugin
types (ADR-0053).

The package is `dsp-plugins` and the bundle is `BitShop`, which `bundler.toml` at the
workspace root decides. The first is the name a reader of the workspace meets, the second is
the name a user reads in a plugins folder, and ADR-0055 says why they are two facts.

```powershell
cargo xtask bundle dsp-plugins --release   # target/bundled/BitShop.{vst3,clap}
cargo xtask bundle-variants                # BitShop-avx2 and BitShop-avx512
cargo xtask render [reverb] [1672x1080]    # the Lab's columns, without a host
cargo xtask render delay [1120x1140]       # a front end's own panel
```

## The six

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
| Tremolo | `dev.bitshop.tremolo` | `dsp_core::Tremolo`, a `Character` block and a dry path | 15 |
| Micropitch | `dev.bitshop.micropitch` | `dsp_core::Micropitch` on a summed bus | 10 |
| Modulation | `dev.bitshop.modulation` | `dsp_core::StereoDelay` then `dsp_core::Phaser` | 32 |
| Phaser | `dev.bitshop.phaser` | `dsp_core::Phaser`, an allpass cascade | 12 |
| Spring | `dev.bitshop.spring` | `dsp_core::SpringTank` in an amplifier | 5 |
| Ring | `dev.bitshop.ring` | `dsp_core::RingMod`, one carrier on the gain | 10 |

Two are views of the chain and seven are chains over core components, and each was placed
by measurement rather than taste: `--bin flange`, `--bin micropitch` and R73 are ADR-0053's
records, and `--bin phaser` is ADR-0056's for the one that carries two structures.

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

`editor`, `assets`, `background`, `help` and `raster` are the panel's own, `presets` turns a
resolved core preset into parameters, and `headless` draws any panel without a host (R48).
`MAX_DELAY_SECS` and `MAX_PREDELAY_MS` sit at the root because all four tiers reach for them:
a range promises them, the tempo clamp respects them, and `prepare` allocates against them.
`lib.rs` re-exports the public types flat, so the tiers are a reading order for this crate and
not a tax on `xtask`.

Two of these need their reason stated rather than inferred.

**A group is the unit a front end composes**, and `#[nested]` inlines its fields without
prefixing their ids, so regrouping cannot change what a saved project reads back. A group no
front end can own in part is doing half the job of being a group — which is what cut
`TailGroup` out of `LateGroup`, on a failing test, and `EarlyMixGroup` out of `EarlyGroup`,
on a design argument that ADR-0053 records as the thinner of the two.

**Nothing in `front/` is shared.** A front end that wants a control another one has reaches
down for the group rather than across for the front end, and the sibling modules are a
listing of what the suite exports rather than a hierarchy to read.

Each is a directory of `mod.rs`, `presets.rs` and `tests.rs`, plus whatever else it alone
needs — `voices.rs` for the Micropitch, `sweep.rs` for the Modulation. The Lab and the
Reverb were single files until they had presets and tests worth separating; their preset
modules hold no table, because these two play the core's own presets rather than a list of
their own, but they are still where the two decisions about them live: which presets are
this panel's, and which of its groups a load may write.

## What this crate does not decide

Not the order of the stages: that is `dsp_core::Engine`, whose header carries the diagram,
and it lives there so that what a preset does can be measured through the path it describes
(ADR-0044, R53). Not what a setting means to a component either (ADR-0045). What is left here
is the range, the divisions and the link flags a resolved preset cannot carry — `presets::Surface` —
and the write-back that turns one into parameters.
