# reverb-lab

Reverb, delay, and modulation plugins for VST3 and CLAP, written in Rust, plus the measurement workspace they are built in.

The claim the whole project rests on is that delay and reverb are **one structure**, not two effects.
A feedback delay network whose mixing matrix is the identity is a bank of independent delay lines; the same network with the matrix opened up is a reverb. So delay, multi-tap and reverb are positions on one axis rather than three algorithms, and **Density** is the control that walks it ([ADR-0028](docs/adr/0028-the-continuum-is-one-matrix-parameter.md)).

## Releases (VST or CLAP)

A prebuilt Windows zip is on the [releases page](https://github.com/mjcourte/reverb-lab/releases), with its install steps in `INSTALL.txt`. Anywhere else, or to run what is on `master`, build it. You need Rust 1.95 or newer:

```sh
cargo xtask bundle dsp-plugins --release
```

That writes `target/bundled/BitShop.vst3` and `BitShop.clap`, each carrying all thirteen plugins. On macOS use `bundle-universal` instead, which puts both architectures in one bundle, which is what a DAW there expects:

```sh
cargo xtask bundle-universal dsp-plugins --release
```

Then copy the bundle where your host looks:

| | VST3 | CLAP |
| --- | --- | --- |
| macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` |
| Windows | `%COMMONPROGRAMFILES%\VST3` | `%COMMONPROGRAMFILES%\CLAP` |
| Linux | `~/.vst3` | `~/.clap` |

## The Plugins

**Lab** is the workbench: a micropitch, two tap engines for the early reflections, the network for the tail and a tremolo, with a level from each into every one after it. **Reverb** is the network opened dense. The other eleven are chains over the same components rather than views of the whole engine: Dual Delay, Mono Delay, Mega Delay, Multitap Delay, Tremolo, Flutter, Micropitch, Modulation, Phaser, Spring and Ring.

[`front/README.md`](crates/dsp-plugins/src/front/README.md) is the index, with a page for each and the measurement that placed it.

## Playing it

Three macros carry most of the sound. Each drives several things underneath, staged so that the middle of the sweep is a place you would want to stop:

| Macro | Sweeps from | to | What moves underneath |
| --- | --- | --- | --- |
| **Density** | a single tap | a continuous wash | line count, scatter, both diffusions, pan spread, modulation depth |
| **Character** | clean | an old machine | drive, clock coupling, word length, sample hold, hysteresis, valve, damping, wobble |
| **Tone** | warm | even | loop damping, bass multiply, its crossover |

The parameter space is continuous and mostly unnamed, which is the design but makes it hard to explore, so every plugin opens on a menu of named starting points. The Reverb and the Lab play the engine's own, listed here; every other plugin's menu is on its own page under [`front/`](crates/dsp-plugins/src/front/README.md).

* **Reverb**: Ambience, Room, Chamber, Plate, Rich Plate, Hall, Cathedral, Cloud, Undertow, Glassworks, Driftwood, Nebula, Event Horizon, Keyhole, Gated Plate
* **Lab**, the delay and the reverb together: Cascade, Gravity Well, Shatter, Breathing Room, Tape Cathedral, Threshold, Carousel, Lilt, Pressure, Concert Hall, Halo, Lighthouse, Motel, Loom

Every preset carries a value for *every* parameter rather than a sparse set of overrides, so Plate sounds like Plate whatever you tried before it, and the reverb presets sit on the coordinates of the measured landmarks, so Hall here and Hall there are the same place.

A preset describes the instrument rather than the controls, so every one of them can be played by a measurement:

```sh
cargo run --release -p dsp-measure --bin presets
```

| preset | asks | 250 Hz | 500 Hz | 2 kHz | 8 kHz | mixing time |
| --- | --- | --- | --- | --- | --- | --- |
| Ambience | 0.30 | 0.38 | 0.31 | 0.30 | 0.25 | 188 ms |
| Room | 0.80 | 0.96 | 0.89 | 0.79 | 0.57 | 218 ms |
| Chamber | 1.50 | 1.83 | 1.71 | 1.48 | 1.03 | 108 ms |
| Plate | 2.20 | 2.33 | 2.30 | 2.15 | 1.30 | 48 ms |
| Rich Plate | 2.80 | 2.86 | 2.98 | 2.63 | 1.53 | 58 ms |
| Hall | 2.60 | 3.32 | 2.95 | 2.49 | 1.68 | 118 ms |
| Cathedral | 6.00 | 7.74 | 6.70 | 5.44 | 4.08 | 162 ms |
| Cloud | 14.00 | 17.36 | 15.36 | 11.88 | 7.51 | 188 ms |

### Your own presets

Every panel's header carries a **User** button beside the factory menu: save what is on screen under a name, load it back, rename it, delete it. Saving over a name is how you edit one. Each is a small JSON file, one folder per plugin:

| | |
| --- | --- |
| macOS | `~/Library/Application Support/BitShop/presets/<plugin>/` |
| Windows | `%LOCALAPPDATA%\BitShop\presets\<plugin>\` |
| Linux | `$XDG_DATA_HOME/BitShop/presets/<plugin>/` (or `~/.local/share/...`) |

## If you only want to ship a plugin, use JUCE

Genuinely. [JUCE](https://github.com/juce-framework/JUCE) is a mature C++ framework with a complete GUI toolkit and one codebase that wraps VST3, AU, AUv3, AAX and LV2, and it is dual AGPLv3 and commercial. If your goal is a product, it will get you there faster than anything here will.

This repository deliberately leans on none of that, and that is the whole exercise rather than an oversight. `dsp-core` has no dependencies at all, on purpose. The format shell is [nice-plug](https://crates.io/crates/nice-plug) rather than a wrapper covering five formats, so there are two formats and no AAX path, and there will not be one. The editor is written here down to the knob, including the host's begin/set/end gesture calls, because the gestures were the part no dependency was going to provide ([`editor/README.md`](crates/dsp-plugins/src/editor/README.md)). Every claim about the DSP comes from a measurement bin rather than from a library's reputation.

That is a bad trade for shipping and a good one for learning, which is what this is for.

## Known rough edges

Honest ones, as of now:

* **Text entry into a panel is unreliable in some hosts.** The host owns keyboard focus and sees no native text field where egui draws its own widgets, so a value you try to type may never arrive. Upstream and open: [nih-plug 219](https://github.com/robbert-vdh/nih-plug/issues/219), with [nih-plug 105](https://github.com/robbert-vdh/nih-plug/issues/105) for the `TextEdit` case. Knobs, drags and the mouse wheel are unaffected.
* **On Windows the transport spacebar does not reach the host.** A separate problem, running the other way: the editor surrenders focus and answers that it does not want the key, and baseview's Windows backend reads the message, discards that answer and blanks it. macOS honours it, so the fix that exists has always been dead on one platform. Filed as [issue 77](https://github.com/mjcourte/reverb-lab/issues/77), with the trace in [`editor/DEAD-ENDS.md`](crates/dsp-plugins/src/editor/DEAD-ENDS.md).
* **Window size is not persisted with preset state**, which the framework dropped deliberately ([ADR-0021](docs/adr/0021-depend-on-published-crates.md)).
* **The bundle carries about 6 MB of baked background noise**, because the renderer hardcodes RGBA 8-bit where a 2-bit palette would do ([`editor/README.md`](crates/dsp-plugins/src/editor/README.md)).

## Where the writing lives

* A module's own `README.md`, beside its `mod.rs`, says what is there, the mathematics it rests on and the decisions behind it.
* A module's `DEAD-ENDS.md` carries the closed ideas, the measurement that closed each, and a **Retracted** section for figures that turned out to be artefacts.
* [`docs/adr/`](docs/adr/README.md) holds only the dozen decisions that govern more than one crate or that govern practice. Everything not built yet is a GitHub issue.

Start at [`crates/dsp-core/README.md`](crates/dsp-core/README.md) for the components, [`crates/dsp-plugins/README.md`](crates/dsp-plugins/README.md) for the plugins and [`crates/dsp-measure/README.md`](crates/dsp-measure/README.md) for how anything here gets measured, and [`crates/dsp-bench/README.md`](crates/dsp-bench/README.md) for what it costs.
