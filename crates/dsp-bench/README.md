# dsp-bench

What things cost, as [Criterion](https://criterion-rs.github.io/book/) benchmarks. It answers two questions: what a change added, and what a feature costs while nobody is using it.

| Target | Drives | Says |
| --- | --- | --- |
| `core` | the components and `Engine` | which stage the time goes to |
| `plugin` | every front end through its own `Plugin::process` | what a player pays, with the meters, the smoothing and the parameter resolve |

Two levels, because neither answers alone. The balance meter exists only in the plugin, so `core` cannot see it, and a plugin's total does not say which stage it went to.

```sh
cargo bench -p dsp-bench --bench plugin                              # everything
cargo bench -p dsp-bench --bench plugin -- meters                    # rows matching a regex
cargo bench -p dsp-bench --bench plugin -- --save-baseline before    # then make the change
cargo bench -p dsp-bench --bench plugin -- --baseline before
cargo bench -p dsp-bench --no-default-features --bench core          # without building the GUI
```

**Every figure is nanoseconds a sample**, whatever the block size. At 48 kHz one core has 20,833 of them, so 208 ns is 1 %. The build is the release profile, which is what ships, and the link takes minutes for that reason.

## Keeping results

```sh
cargo xtask bench plugin -- meters    # the same run, then recorded
cargo xtask bench core                # --no-default-features is added for core
```

This runs the target and writes what it measured to `results/<machine>.csv`, where the machine is named from its CPU and OS, as in `11th-gen-intel-core-i7-11700-windows`. A run only writes the file of the host it ran on, so each machine keeps its own record without any setup. A run merges: the rows it measured are replaced, and every other row keeps the date (UTC) and commit it was last measured at. A commit marked `-dirty` had changes outside `results/` when it was measured. The figure is the one Criterion prints as `time:`, with its 95 % bounds.

The noise rule below holds between two rows of one file. Rows from two files are two machines, and they say nothing about each other.

## Reading a figure

**Let the machine go quiet.** A compiler running beside it read the same binary 20 to 100 % slower. `meters/balance` is the check: it is the same code in every build, so if it has moved then everything has.

**A difference between two runs under 10 % is noise.** An unchanged binary run twice gave a median move of 4.5 % and a worst of 10.3 %, and the moves were mostly in one direction, so it is the machine's speed drifting and not scatter that averages out. Criterion's own "improved" and "regressed" do not know this.

**A small stage is measured in `core`, not by toggling it on the Lab.** The gate costs 5 ns and the Lab a thousand, so `toggle/gate` is inside the noise and `stage/gate` is not.

**A rebuild can move a row that did not change**, because code layout moved. `dsp-core/src/primitives/allpass/DEAD-ENDS.md` has a 1.39x reading that was only that. Two paths in one binary is the stronger comparison.

## Components

512-sample blocks, i7-11700, Windows. These are for scale; take your own baseline to compare against.

| Row | ns/sample |
| --- | --- |
| `fdn/lines` 1, 2, 4, 8, 16 | 68, 112, 206, 395, 697 |
| `delay/taps` 1, 2, 4 | 61, 97, 169 |
| `delay/pair`, the engine's two early delays | 123 |
| `stage/gate` off, on | 4.8, 5.1 |
| `stage/duck` off, on | 5.1, 24 |
| `stage/limiter` under, over the ceiling | 3.2, 3.5 |
| `stage/tank` off, on | 0.9, 25 |
| `stage/wet filters` | 6.2 |
| `stage/loudness`, one side of the balance meter | 11 |
| `meters/balance`, both sides | 25 |
| `engine/default` | 1043 |
| `engine/delays unfed`, against the row above in the same run | about -110 |

### The resonance detector

On an Apple M-series host, so these are not comparable with the table above and `engine/default` is quoted beside them from the same run:

| Row | ns/sample |
| --- | --- |
| `resonance/sharpness` 1, 2, 3, 6 (41, 79, 117, 230 bins) | 82, 172, 255, 567 |
| `resonance/order` 1, 2, 4, at 117 bins | 167, 259, 541 |
| `resonance/span` 40..16k, 40..300, 2k..8k (117, 20, 37 bins) | 258, 42, 80 |
| `engine/default`, the same run | 551 |

**The cost is only the bin count.** 2.1 to 2.2 ns a bin across every row, whether the bins come from sharpness or from the width of the span, which is what says the median and the hold are not where the time goes: they run once a block and disappear into the per-sample filtering. Within that, a section is about 1.2 ns a bin and the rest is the window and the per-block work.

At the defaults the detector is 255 ns a sample, which is **about half the whole engine**. That is the figure to argue with before putting one in a signal path. The levers are all the same lever: 40 to 300 Hz is 42 ns, and order 1 at sharpness 3 is 167.

## Front ends

At their defaults with the editor closed, which is how `Rig` runs them. Before and after the balance meter was made to run only while the editor is open:

| Front end | Metered | Not | |
| --- | --- | --- | --- |
| Tremolo | 27 | 3.1 | -88 % |
| Ring | 36 | 13 | -65 % |
| Phaser | 38 | 18 | -53 % |
| Flutter | 45 | 26 | -42 % |
| Mono Delay | 93 | 72 | -23 % |
| Dual Delay | 92 | 73 | -20 % |
| Micropitch | 67 | 57 | -15 % |
| Multitap Delay | 94 | 80 | -15 % |
| Mega Delay | 166 | 144 | -13 % |
| Modulation | 134 | 121 | -10 % |
| Lab, Reverb, Spring | 1040 to 1500 | | inside the noise |

An open editor costs the 25 ns back. The columns are two builds, and the second also carries the engine's pitch and tremolo inserts, which only the Lab and the Reverb run.

## What the first run found

**The Reverb ran two delays nobody heard.** It has no early stage, yet the engine ran the pair and multiplied it by zero. The engine now steps over a pair nothing has fed. `engine/default` against `engine/delays unfed` is about 110 ns, some 11 % of the engine: the median of eight alternating pairs in one build, six of them between 93 and 228 and the other two, 47 and -98, on a machine whose speed was drifting.

**Small blocks cost the Lab 1.7 times as much.** 1898 ns a sample at 64 against 1120 at 512, which is about 57 µs of work done once a block. Applying the settings is 22 µs of it, and the rest is not attributed yet.

**Denormal input costs no more than noise, and clap-validator's warning about it is its own cost.** Its `process-audio-denormals` test reports the Tremolo, the Phaser and the Ring at two to four times slower, but its clock also covers making the input, on a thread that flushes nothing. Making a stereo block that way took about 3 ns a sample for noise and 57 for denormals, so the plugins that cost least read worst. Through `process` alone, `denormal` against `suite` is 4.2 against 4.2 for the Tremolo, 17 against 17 for the Phaser and 13 against 13 for the Ring.

The guard is what holds that. The phaser's core on the same input is 15 ns with `DenormalGuard` and over 400 without it. Setting the guard a level further out, over the scan in `containment.rs` as well, moved nothing.

**A bypassed gate or ducker is not worth chasing.** Following the key so that its bar still reads costs about 5 ns.
