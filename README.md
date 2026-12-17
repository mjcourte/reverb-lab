# reverb-lab

Thirteen reverb, delay and modulation plugins for VST3 and CLAP, written in Rust with no allocation on the audio thread, plus the measurement workspace they are built in.

The claim the whole project rests on is that delay and reverb are **one structure**, not two effects. A feedback delay network whose mixing matrix is the identity is a bank of independent delay lines; the same network with the matrix opened up is a reverb. So delay, multi-tap and reverb are positions on one axis rather than three algorithms, and **Density** is the control that walks it ([ADR-0028](docs/adr/0028-the-continuum-is-one-matrix-parameter.md)).

## Getting it

There are no prebuilt bundles yet, so building it is the only way in for now. You need Rust 1.80 or newer and nothing else:

```
cargo xtask bundle dsp-plugins --release
```

That writes `target/bundled/BitShop.vst3` and `BitShop.clap`, each carrying all thirteen plugins. On macOS use `bundle-universal` instead, which puts both architectures in one bundle, which is what a DAW there expects:

```
cargo xtask bundle-universal dsp-plugins --release
```

Then copy the bundle where your host looks:

| | VST3 | CLAP |
| --- | --- | --- |
| macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` |
| Windows | `%COMMONPROGRAMFILES%\VST3` | `%COMMONPROGRAMFILES%\CLAP` |
| Linux | `~/.vst3` | `~/.clap` |

**Take the CLAP build if licensing matters to you.** The VST3 export path links Steinberg's GPL-licensed interfaces and inherits that restriction; the CLAP build links none of it. See [Licensing](#licensing).

If you build a bundle to give to somebody else, do not add `target-cpu=native`. A native build does not travel, and the architecture levels are already set per target in `.cargo/config.toml` ([ADR-0025](docs/adr/0025-name-the-instruction-set-in-the-artifact.md)).

## The thirteen

One instrument's worth of controls is far too much for one screen, so the bundle exports thirteen plugins over one core, from one build ([ADR-0053](docs/adr/0053-the-plugin-becomes-a-suite-of-front-ends.md)). The host lists them separately, each with its own parameter set and its own panel.

**Lab** is the workbench and shows everything. **Reverb** is the network opened dense. The other eleven are chains over the same components rather than views of the whole engine: Dual Delay, Mono Delay, Mega Delay, Multitap Delay, Tremolo, Flutter, Micropitch, Modulation, Phaser, Spring and Ring.

[`front/README.md`](crates/dsp-plugins/src/front/README.md) is the index, with a page for each and the measurement that placed it. `cargo xtask render reverb` draws any panel to a PNG without a host.

## Playing it

Three macros carry most of the sound. Each drives several things underneath, staged so that the middle of the sweep is a place you would want to stop:

| Macro | Sweeps from | to | What moves underneath |
| --- | --- | --- | --- |
| **Density** | a single tap | a continuous wash | line count, scatter, both diffusions, pan spread, modulation depth |
| **Character** | clean | an old machine | drive, clock coupling, word length, sample hold, hysteresis, valve, damping, wobble |
| **Tone** | warm | even | loop damping, bass multiply, its crossover |

The parameter space is continuous and mostly unnamed, which is the design but makes it hard to explore, so thirty named starting points sit along the top of the editor:

* **Delay**: Slapback, Ping Pong Delay, Dual Mono Delay, Tape Echo, Dotted 8th (sync), Circular Delays, Dual Digital, Bucket Brigade, Lo-Fi Digital
* **Modulation**: Micropitch, Chorus, Symphonic, Tri-Stereo, Flange
* **Reverb**: Ambience, Room, Chamber, Plate, Hall, Cathedral, Cloud
* **Both halves at once**: Undertow, Glassworks, Driftwood, Nebula, Cascade, Gravity Well, Shatter, Breathing Room, Tape Cathedral

That last group is the chain rather than either half of it: a delay feeding a tail, or a tail with something moving inside it, which is what the Lab is for. Every preset carries a value for *every* parameter rather than a sparse set of overrides, so Plate sounds like Plate whatever you tried before it, and the reverb presets sit on the coordinates of the measured landmarks, so Hall here and Hall there are the same place.

A preset describes the instrument rather than the controls, so every one of them can be played by a measurement:

```
cargo run --release -p dsp-measure --bin presets
```

| preset | asks | 250 Hz | 500 Hz | 2 kHz | 8 kHz | mixing time |
|---|---|---|---|---|---|---|
| Ambience | 0.30 | 0.38 | 0.31 | 0.30 | 0.25 | 188 ms |
| Room | 0.80 | 0.96 | 0.89 | 0.79 | 0.57 | 218 ms |
| Chamber | 1.50 | 1.83 | 1.71 | 1.48 | 1.03 | 108 ms |
| Plate | 2.20 | 2.33 | 2.30 | 2.15 | 1.30 | 48 ms |
| Hall | 2.60 | 3.32 | 2.95 | 2.49 | 1.68 | 118 ms |
| Cathedral | 6.00 | 7.74 | 6.70 | 5.44 | 4.08 | 162 ms |
| Cloud | 14.00 | 17.36 | 15.36 | 11.88 | 7.51 | 188 ms |

Decay in seconds per octave band, which is the only honest way to quote one ([ADR-0023](docs/adr/0023-quote-decay-per-band.md)). The Decay control is the 2 kHz column to within a few per cent across a fifty-fold range, and the bass runs a fifth to a quarter longer, because in-loop damping takes energy out of the top and leaves the bottom with only the explicit gain. The delay presets are absent because a train of discrete repeats is not a straight-line decay, and the bin reports a dash rather than a number for one.

### Your own presets

Every panel's header carries a **User** button beside the factory menu: save what is on screen under a name, load it back, rename it, delete it. Saving over a name is how you edit one. Each is a small JSON file, one folder per plugin:

| | |
|---|---|
| macOS | `~/Library/Application Support/BitShop/presets/<plugin>/` |
| Windows | `%LOCALAPPDATA%\BitShop\presets\<plugin>\` |
| Linux | `$XDG_DATA_HOME/BitShop/presets/<plugin>/` (or `~/.local/share/...`) |

Not beside the `.vst3`, where plugins traditionally put them and where Windows will not let them write. The files hold **plain** values, `350` milliseconds rather than `0.17` of some range, so a preset survives a range changing underneath it; that has already happened once, when the delay time range went from 1.2 to 2 seconds.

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

There is a lot of it, and one copy of each fact. A module's own `README.md`, beside its `mod.rs`, says what is there, the mathematics it rests on and the decisions behind it; a `DEAD-ENDS.md` beside that one carries the closed ideas, the measurement that closed each, and a **Retracted** section for figures that turned out to be artefacts. [`docs/adr/`](docs/adr/README.md) holds only the dozen decisions that govern more than one crate or that govern practice. Everything not built yet is a GitHub issue.

Start at [`crates/dsp-core/README.md`](crates/dsp-core/README.md) for the components, [`crates/dsp-plugins/README.md`](crates/dsp-plugins/README.md) for the plugins and [`crates/dsp-measure/README.md`](crates/dsp-measure/README.md) for how anything here gets measured.

## Contributing

Please read [CONTRIBUTING.md](CONTRIBUTING.md) first. It is short, and the conventions in it are unusual enough that not reading it is the main source of rework.

## Licensing

`dsp-core`, `dsp-measure` and `xtask` are **MIT OR Apache-2.0**: see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).

`dsp-plugins` is **GPL-3.0-or-later**, and not by choice: see [crates/dsp-plugins/LICENSE](crates/dsp-plugins/LICENSE). `nice-plug` is ISC, as `nih-plug` was, but its VST3 export path links Steinberg's GPL-licensed VST3 interfaces, so anything built through it inherits that. The CLAP build links none of it and carries no such restriction, which is why it is the one to reach for if the licence matters to you.

[LICENSES.md](LICENSES.md) is the map of which crate is under which.
