# reverb-lab

A reverb and delay plugin, and the workspace it is measured in. VST3 and CLAP, written in Rust, with no allocation on the audio thread.

It is one structure rather than two effects. A feedback delay network with its mixing matrix set to the identity is a bank of independent delay lines; the same network with the matrix opened up is a reverb. So "delay" and "reverb" are two ends of one control, and the useful places in between, the cluster of early reflections and the thickening multi-tap "plex", are positions on it rather than separate modes. [ADR-0028](docs/adr/0028-the-continuum-is-one-matrix-parameter.md) is the argument; **Density** is the control.

Three macros carry most of the sound. Each drives several things underneath, staged so the middle of the sweep is a place you would want to stop:

| Macro | Sweeps from | to | What moves underneath |
| --- | --- | --- | --- |
| **Density** | a single tap | a continuous wash | line count, scatter, both diffusions, pan spread, modulation depth |
| **Character** | clean | an old machine | drive, clock coupling, word length, sample hold, hysteresis, valve, damping, wobble |
| **Tone** | warm | even | loop damping, bass multiply, its crossover |

## Design stance

Three rules. Everything in the module READMEs is an application of one of them.

1. **Parameter space over preset lists.** Named sounds, hall, plate, tape, are *regions* in a continuous space and not separate algorithms. Where a named sound genuinely needs a different operator rather than different coefficients, say so explicitly instead of pretending a knob covers it.
2. **Measure, don't assert.** Every claim about decay, density or cost gets a number from `dsp-measure`. "Sounds about right" is not a decay time, and decay is quoted per octave band ([ADR-0023](docs/adr/0023-quote-decay-per-band.md)).
3. **One structure where one structure will do.** Delay, multi-tap and reverb are the same machine at different settings ([ADR-0028](docs/adr/0028-the-continuum-is-one-matrix-parameter.md)). Duplicated signal paths are a last resort, and a mode needs a structural obstruction rather than a convenience ([ADR-0029](docs/adr/0029-what-is-allowed-to-be-a-mode.md)).

**Where the writing lives.** A module's own `README.md`, beside its `mod.rs`, says what is there, the mathematics it rests on and the decisions behind it; a `DEAD-ENDS.md` beside that one carries the closed ideas, the measurement that closed each, and a **Retracted** section for figures that turned out to be artefacts. `docs/adr/` holds only the dozen decisions that govern more than one crate or that govern practice.

## Installing

Build the bundle and copy it into place:

```
cargo xtask bundle dsp-plugins --release
```

That writes `target/bundled/BitShop.vst3` and `.clap`. The package is `dsp-plugins` and the bundle is `BitShop`, which `bundler.toml` decides ([ADR-0055](docs/adr/0055-the-plugin-crate-is-named-for-the-collection-it-is-and-the-bundle-for-the-product.md)). VST3 goes in `%COMMONPROGRAMFILES%\VST3` on Windows or `~/.vst3` on Linux; CLAP goes in `%COMMONPROGRAMFILES%\CLAP` or `~/.clap`. The CLAP build is the one with no licensing restriction, see [Licensing](#licensing).

On macOS, one bundle can carry both architectures, which is what a DAW there expects:

```
cargo xtask bundle-universal dsp-plugins --release
```

The build targets two architectures and no others: 64-bit x86 at `x86-64-v3`, which is AVX2 and FMA and which any CPU from about 2015 carries, and arm64 at its own baseline, since AArch64 already carries NEON and FMA and naming a level there could only narrow it. `.cargo/config.toml` sets the level per architecture rather than globally, so neither build needs a `RUSTFLAGS` override. The x86 level is explicit rather than `target-cpu=native` because native does not travel. A bundle built with it on an AVX-512 machine dies on `vcvtusi2ss` within half a minute of loading on a CPU without it, which is how [ADR-0025](docs/adr/0025-name-the-instruction-set-in-the-artifact.md) came to exist. To check what an artifact actually contains:

```
objdump -d target/bundled/BitShop.vst3 | grep -c zmm
```

## Playing it

### Presets

The parameter space is continuous and mostly unnamed, which is the design but makes it hard to explore. Thirty named starting points sit along the top of the editor:

* **Delay**: Slapback, Ping Pong Delay, Dual Mono Delay, Tape Echo, Dotted 8th (sync), Circular Delays, Dual Digital, Bucket Brigade, Lo-Fi Digital
* **Modulation**: Micropitch, Chorus, Symphonic, Tri-Stereo, Flange
* **Reverb**: Ambience, Room, Chamber, Plate, Hall, Cathedral, Cloud
* **Both halves at once**: Undertow, Glassworks, Driftwood, Nebula, Cascade, Gravity Well, Shatter, Breathing Room, Tape Cathedral

The last group is the chain rather than either half of it: a delay feeding a tail, or a tail with something moving inside it, which is what the Lab is for.

The reverb presets sit on the coordinates of the measured landmarks in `regions`, so "Hall" here and Hall there are the same place, with each region's `suggested_t60` as the decay. Delay times are written in milliseconds and converted through the active range, so they mean what they say.

Every preset carries a value for *every* parameter rather than a sparse set of overrides. A sparse preset would leave the rest wherever the last one put them, so Plate would sound different depending on what you tried before it. In the source each one starts from `Preset::base()` and overrides what it needs, so the literals stay short while the result stays complete. A test round-trips every value through its parameter's own normalisation, because an out-of-range preset value does not fail loudly. It clamps, and then the preset sounds like something nobody chose.

### Your own presets

Every panel's header carries a **User** button beside the factory menu: save what is on screen under a name, load it back, rename it, delete it. Each is a small JSON file, one folder per plugin:

| | |
|---|---|
| Windows | `%LOCALAPPDATA%\BitShop\presets\<plugin>\` |
| macOS | `~/Library/Application Support/BitShop/presets/<plugin>/` |
| Linux | `$XDG_DATA_HOME/BitShop/presets/<plugin>/` (or `~/.local/share/...`) |

Not beside the `.vst3`, which is where plugins traditionally put them and where Windows will not let them write: the usual install path is under Program Files. One folder per front end rather than one for the bundle, because the thirteen plugins share a binary but not a parameter set, and a Spring preset is not a thing the Mega Delay can load.

The files hold **plain** values, `350` milliseconds rather than `0.17` of some range, so a preset survives a range changing underneath it. That has already happened once: the delay time range went from 1.2 to 2 seconds, and every normalised preset would have moved.

Saving over a name is how you edit one, so there is no separate Edit button. Deleting asks once, because it is the only thing here that cannot be undone from the panel.

A preset is a description of the instrument rather than of the controls ([`instrument/README.md`](crates/dsp-core/src/instrument/README.md)), so every one of them can be played by a measurement:

```powershell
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

Decay in seconds per octave band, which is the only honest way to quote one (ADR-0023). The Decay control is the 2 kHz column to within a few per cent across a fifty-fold range, and the bass runs a fifth to a quarter longer: in-loop damping takes energy out of the top and leaves the bottom with only the explicit gain. The delay presets are left out of the table because a train of discrete repeats is not a straight-line decay, and the bin reports a dash rather than a number for one.


### The suite: thirteen plugins over one core

One instrument's worth of controls is a lot to have on screen at once, so the bundle exports thirteen plugins rather than one. The host lists them separately, each with its own parameter set and its own panel, and all of them are one build over one `dsp-core` ([ADR-0053](docs/adr/0053-the-plugin-becomes-a-suite-of-front-ends.md)).

**Lab** is the workbench and shows everything. **Reverb** is the network opened dense. The other eleven are chains over core components rather than views of the whole engine: Dual Delay, Mono Delay, Mega Delay, Multitap Delay, Tremolo, Flutter, Micropitch, Modulation, Phaser, Spring and Ring.

[`crates/dsp-plugins/src/front/README.md`](crates/dsp-plugins/src/front/README.md) is the index, with a page for each, and says which measurement placed it. `cargo xtask render reverb` draws any panel without a host.


### A chorus is a position on the axis, and the sweep has a shape control

The project's claim is that delay and reverb are one structure walked by one control. A multi-voice chorus is the same claim pointed at the modulation family: a network whose matrix is near identity, whose lines are at chorus lengths and whose modulation is up *is* a bank of detuned voices summed. It measures as one (`--bin chorus`):

```
  setting                              n   first   last   spread      far    T60
  Chorus preset (the stereo delay)     1    19.5   19.5     12.5     0.0%   0.01
  Symphonic preset (the network)       5    10.2   31.9     10.5     0.0%      -
  network: size 0.25, density 0.15, depth 1.5   6    10.2   32.9     21.0     0.1%      -
  network: size 0.25, density 0.15, no sweep   6    10.2   35.9      1.0     0.0%      -
  network: a small room (size 1.0, 0.8)  58    31.9   59.8      1.0     0.0%   1.31
```

`n` is how many arrivals land in the first 60 ms, spread is the half-width in cents holding 80 % of the energy around a 440 Hz carrier, and T60 is at 500 Hz, a dash meaning the decay is not a straight line, which is what "no tail" looks like. The **Symphonic** preset is that point: five voices between 10 and 32 ms, the same detune as the Chorus preset gets from one voice a side, and nothing left behind them. Grow the size and the density and the same machine is a room; that is the axis, not a mode.

**Tri-Stereo** places those voices across the field instead of at its edges, which is a topology rather than a feature. Width alternates the lines left and right, so a wide chorus has its voices at the two edges with nothing between them; four rings at full separation give each group its own place, and the lines inside a group are the voices there. The first four arrivals land at +1.00, +0.50, -0.50 and -1.00 (`--bin chorus`, which prints the field voice by voice), which no setting of Width produces.

**Mod Skew** bends the sweep. The analogue choruses worth copying are "asymmetric sine-ish", a sine rising and falling at different rates because the circuit charging the sweep is not the circuit discharging it, so this is one control over the shapes that exist rather than a longer list of them. Zero is exactly the shape Shape names (`--bin lfo`, at 1.5 ms and 0.8 Hz):

```
  shape        skew   peak at       up     down    sharp    flat
  Sine         -0.9     0.353   +23.50    -9.57     28.0    13.5
  Sine         +0.0     0.250   +13.03   -13.16     16.0    16.0
  Sine         +0.9     0.147    +9.51   -23.86     13.0    28.5
```

Up and down are the extremes of detune the sweep itself produces; sharp and flat are how far a played 440 Hz tone's energy actually reaches each side of the carrier. At full skew one side of the line reaches twice as far as the other, which answers the question that made this worth measuring rather than assuming: at chorus depths the asymmetry is not lost in the interpolator.

### Taps: a train, or a figure that comes round

The delay is heard from up to four places on its line. **Spacing** says how far apart they sit, as a multiple of the delay time, and which side of the first repeat they fill: it is signed. Forwards is a train of echoes marching away from the loop. Backwards the taps fill the time *before* the first repeat, so the delay time is the end of the figure rather than its first step, and each lap plays the figure again instead of averaging it into a wash. That is the PCM70's Circular Delays, and it is the preset of that name: three arrivals a third of an 876 ms lap apart, hard right, hard left, centre.

```
  Circular Delays (3 taps, spacing -0.333)
       291.1 ms   balance +1.00    +0.00 dB
       583.9 ms   balance -1.00    +1.47 dB
       875.9 ms   balance +0.00    +0.42 dB
      1167.9 ms   balance +1.00    -8.17 dB
      1459.8 ms   balance -1.00    -7.62 dB
      1751.8 ms   balance +0.00    -8.00 dB
```

Balance is +1 hard right, -1 hard left; levels are the energy in each arrival, relative to the first. A lap costs about 8 dB where the feedback alone is 6: the rest is the in-loop damping taking the top off a broadband impulse on every pass. Positions are multiples of the delay time, so the figure follows Range and tempo sync without knowing they exist, and an 876 ms lap is three beats at 146 BPM. **Spread** decides how much of the image is the taps' own: at zero each tap is heard where its line already sits. [`primitives/README.md`](crates/dsp-core/src/primitives/README.md).

### Density: one tap to a wash

The headline control. It drives six structural settings at once, with staggered knees so that scatter opens before diffusion and modulation arrives last:

```text
  density   0                                                        1
            |  a tap      repeats      a cluster       a wash        |
  lines     1 ─ 2 ─ 4 ──────── 8 ──────────── 16 ───────────────────►
  scatter   ────╱ independent taps become a network ╱────────────────►
  line diff ────────╱ each tap smears into a blur ╱─────────────────►
  input dif ────────────────╱ the attack itself softens ╱───────────►
  pan       ───╱ from narrow to the full field ╱─────────────────────►
  mod depth ─────────────────────────╱ the tail starts to move ╱────►
```

The order is the design, not an accident. Scatter opens first because it is the delay-to-reverb axis: it turns independent taps into a network. Diffusion follows, since smearing a still-isolated tap only gives you one blurry echo. Input diffusion is last of the three because it costs transient definition, which is noticed first and forgiven least. Modulation arrives only once the tail is dense enough for pitch movement to read as shimmer rather than wobble.

`density`'s own module docs carry the measured knee positions, and `--density-sweep` regenerates them; they are deliberately not repeated here, so there is one copy to keep true. [`controls/README.md`](crates/dsp-core/src/controls/README.md) is why a macro at all.

**Decay is not on it.** Density and Decay sit side by side in the editor to make that visible: you can walk the whole continuum without changing how long the tail lasts.

### Character: clean to an old machine

One amount, five flavours, and the flavour decides what the amount means. Every block sits *inside* the delay's feedback loop, which is the design decision: repeat *k* passes the shaper *k* times, so the loop is bounded by its own nonlinearity and the quantiser's grain rises to meet the decaying tail. A compressive shaper distorts in proportion to level, so relative distortion *falls* as the echo dies ([`controls/character/DEAD-ENDS.md`](crates/dsp-core/src/controls/character/DEAD-ENDS.md)). [`controls/character/README.md`](crates/dsp-core/src/controls/character/README.md).

```text
  amount          0                                                  1
  Analog   drive  ──────────────────────────────────────────► 0.45
           clock  off ───── cutoff follows the delay time ──► full
           damping  ×1 ──────────────────────────────────────► ×0.75
           wobble   0 ──────────────────────────────────────► 0.12 ms
  Tape     drive  ──────────────────────────────────────────► 0.9
           damping  ×1 ──────────────────────────────────────► ×0.45
           wow      0 ──────────────────────────────────────► 0.35 ms
  Digital  bits    24 ─────────────────────────────────────► 8
           hold     ×1 ──────────────────────────────────────► ×4
           drive    ──────────────────────────────────────────► 0.2
  Tube     valve  ──────────────────────────────────────────► 1
           damping  ×1 ──────────────────────────────────────► ×0.8
  SolidSt. valve  ──────────────────────────────────────────► 1
```

Analog is a bucket-brigade device, so the axis mostly drives the clock coupling: the filter cutoff follows the delay time, as the real clock does, and a compander comes with it because the register's noise floor made one compulsory. Tape is saturation and hysteresis, with wow and flutter kept to the 1 to 3.5 cents a real machine has rather than the chorus a larger figure would give. Digital is word length and sample rate, both in the loop, which is what makes the tail grainy rather than merely the output.

The last two are amplifiers rather than media, so they store nothing: no word length, no clock, no transport and no wow. What they have instead is a recovery that accumulates across repeats, and they differ in the shape of the clip and the length of that recovery, a single-ended stage keeping its even harmonics where a push-pull one cancels them.

Quantisation is the case that cannot be faked outside the loop: an output quantiser adds a fixed error to a shrinking signal, so its noise is constant, while in the loop each pass's error is written to the delay, read back and re-quantised, so grain rises to meet the decaying tail.

**Char In Loop** turns that placement into a control, so you can hear the difference the argument is about.

### Tone: warm to even

One axis for decay colour. Not a tone control in the EQ sense: it changes how the tail decays, not what comes out:

```text
  tone            0 (warm)                                  1 (even)
  loop damping    7 kHz ──────────────────────────────────► 18 kHz
  bass multiply   ×1.8 ───────────────────────────────────► ×0.9
  crossover       240 Hz ─────────────────────────────────► 450 Hz
```

All three are geometric, so the middle of the control is the geometric mean rather than the arithmetic one.

The floor at 7 kHz is deliberate and is the part worth knowing: in-loop damping below it makes the tail *throb*, because damping inside the loop shortens the high-frequency decay, and what is left is narrowband. A short window of a narrowband tail holds fewer independent samples, so its envelope fluctuates audibly, 17.9 % against 8.0 % with the loop left open, and modulation cannot restore bandwidth that damping removed. [`controls/README.md`](crates/dsp-core/src/controls/README.md).

So **darkness is the post low-pass's job, not this one.** That is also why the region map reads *effective* brightness, the lower of in-loop damping and the post filter: Hall and Cathedral are darker than the loop will go, and are only reachable outside it. The same page carries it.

### Mix topology: how the lines talk

**Scatter** is the continuous axis, from independent lines to all-to-all:

```text
  Scatter 0                          Scatter 1
   1 ──────► 1                        1 ──┬───► 1
   2 ──────► 2                        2 ──┼───► 2
   3 ──────► 3                        3 ──┼───► 3
   4 ──────► 4                        4 ──┴───► 4
   four independent taps              every line feeds every line
```

The matrix is orthogonal at every setting, so sweeping it cannot change the decay *rate*: all decay comes from the explicit per-line gain. It can still change the decay time you *measure*, because a line with in-loop diffusion does not have one decay rate but a spread of them, and mixing narrows that spread (R51, [`fdn/README.md`](crates/dsp-core/src/fdn/README.md)). Full scatter is the *best mixing the line count can do*, which takes an angle table: a 90-degree rotation in each plane is a signed permutation, moving energy between lines instead of spreading it, so a plain sweep reaches its best around two thirds and comes back. The same page has the table.

**Rings** are the other family: energy walks a cycle instead of spreading, which with per-line pan is energy physically travelling across the stereo field.

```text
  1 Ring                      2 Rings                   4 Rings
   ┌─────────────────┐         ┌───────┐ ┌───────┐       ┌──┐ ┌──┐ ┌──┐ ┌──┐
   1 ─► 2 ─► 3 ─► 4 ─┘         1 ─► 2 ─┘ 3 ─► 4 ─┘       1 ─┘ 2 ─┘ 3 ─┘ 4 ─┘
   one path round them all     two independent pairs     each line to itself
```

At two lines a single ring is exactly a ping-pong delay, and that case is genuinely a mode: the permutation's determinant puts it in a different component of `O(N)` from the identity, so no continuous lossless path reaches it. For every other line count there *is* a path, which is what **Ring Amount** sweeps, identity to full ring, continuously. Claiming otherwise was the retraction that produced that control. [ADR-0029](docs/adr/0029-what-is-allowed-to-be-a-mode.md).

**Ring Separation** puts each ring on its own pan position, so a dual-mono tail is actually dual rather than merely wide.

### Series, parallel, or both

The delay and the reverb are two halves of one chain, and three controls decide how they sit relative to each other. All three are continuous, so this is a place you stand rather than a mode you switch:

| | Input → Delay | Input → Reverb | Delay → Reverb |
| --- | --- | --- | --- |
| **Parallel**, the two side by side | up | up | 0 |
| **Series**, the reverb hears only the repeats | up | 0 | up |
| **Both at once** | up | up | up |
| **Reverb alone** | 0 | up | n/a |
| **Delay alone** | up | 0 | 0 |

Series is the one worth trying first if you know the plugin from before: the tail then blooms out of each repeat instead of out of the dry signal, which is a markedly different sound from the same settings.

The feeds are *inputs*. Delay Level and Late Level are outputs, and the difference is audible on a tail that is already ringing: pulling a feed stops a half being given anything new, pulling a level stops you hearing what it still has. Both feeds sit after the gate, so a gate set to Into Effects still applies to each.

### Two recipes

The delay path is a short modulated delay summed with dry, which is exactly a flanger. Two things make that usable rather than nominal:

* **Cubic interpolation** on the modulated tap. Linear interpolation's fractional-delay filter is `(1-f) + f*z^-1`, whose gain at Nyquist is `1-2f`: unity at `f = 0`, a complete null at `f = 0.5`. Sweeping the fraction sweeps the high end in and out, giving a level pump locked to the LFO. The 4-point Catmull-Rom kernel loses 0.8 % at 6 kHz against linear's 7.6 %; there is a test asserting the RMS error is at least 3x better.
* **Ramped LFO.** The oscillator is evaluated at block edges and linearly interpolated across the block. Holding it per block steps the read pointer by a fraction of a sample every block, which is an audible stair in a flanger sweep.

Starting points: **Flange** range, time ~20 %, depth 60 %, rate 0.3 Hz, triangle, feedback 50–80 %, Late Level 0. For chorus, the **Chorus** range, depth 30 %, rate 0.8 Hz, sine, stereo phase 90°, feedback 0.

## The Density control

`Density` is the one knob that matters. It walks the whole range from a clean single repeat to a diffuse cloud, driving line count, scatter, both diffusion stages, pan spread and modulation depth along a staged curve. `Lines (Max)` is a CPU ceiling rather than a second sound control: lowering it takes lines off the top of the journey and leaves the rest where it was, so every count still arrives at the same density it would have arrived at under any other ceiling.

Measure what it actually does:

```powershell
cargo run --release -p dsp-measure -- --density-sweep --t60 2.0
```

That prints echo density, mixing time and T60 at eleven points along the axis. The measured table and the three bugs it caught are in [`controls/README.md`](crates/dsp-core/src/controls/README.md).

Explore the mixing-matrix topologies, including which ring routings are continuously reachable and which can only be modes:

```powershell
cargo run --release -p dsp-measure --bin topology
```

Map the named regions and check that each name is earned:

```powershell
cargo run --release -p dsp-measure -- --regions
```

Nine landmarks, Slapback, Plex, Bloom, Ambience, Room, Chamber, Plate, Hall and Cathedral, defined as volumes rather than presets, so a sound can be inside one, inside two, or described as between them.

**Decay is deliberately not part of a region.** A plate at 1 s and a plate at 4 s are both plates, so `Coord` has no decay axis and moving to a landmark never overwrites a decay you have set. Every region is measured at the same decay, and the separation that earns the names is large: Plex mixes in 452-572 ms against Chamber's 78-142, a factor of four or more, which is the measured reason that choosing between them from a decay knob never worked.

Adjacent landmarks are a different matter, and the tool now says so itself. Mixing time moves with where the modes happen to fall, so `--regions` measures every figure over five mode layouts and reports a pair only when it collides in most of them. The difference is not cosmetic: run against single layouts, the same settings flag Chamber with Plate in one, Room with Hall in another, and three pairs at once in a third. Averaged, one collision survives at a time, currently Ambience and Hall, in three layouts of five.

That looks like a landmark whose name is not earned: at equal decay the two differ by 0.072 in early echo density, 0.020 in mid, 32 ms in mixing time and 0.023 in brightness, all inside the thresholds. The more likely reading is that the measure is blind, and the reason is that the named pair moves. It was Room with Hall until the diffuser delays became fractional, a change aimed at zippering rather than at landmarks, after which Room with Hall fell to two layouts of five and Ambience with Hall rose to four; giving the diffusers a floor they read fractionally at, aimed at the same zippering, took Ambience with Hall back down to three. Two changes to the same control, neither of them about landmarks, and the flagged pair moved both times. Ambience and Hall are nearly an octave and a half apart in size and 0.30 apart in density, so a measure that calls them one region is not seeing size or density. R79 is what to do about it.

All three of the original stretch goals are built: the micropitch doubler, where small detunes splice 96x less often than a full harmonizer, the editor, and the spring, which has its own plugin and the dispersion cascade underneath it ([`effects/README.md`](crates/dsp-core/src/effects/README.md)).

Scatter, the two diffusion amounts, pan spread and modulation depth are no longer exposed individually, because the density spine drives them. They are the obvious candidates to re-expose as bipolar trims once there is an editor to put them in.

## The circular delay

Ping-pong is a ring: energy walks line 1 -> 2 -> ... -> N -> 1. On its own that is not enough to get a rotating multi-tap delay, because an input entering every line at once sounds all N line delays together and buries the circulating pattern among them. **Input Focus** is the control over where the signal enters.

Measured on 4 lines at 23.1 / 40.8 / 72.0 / 127.3 ms, diffusion off (`--bin topology`):

```
  Input Focus 0 (uniform)        Input Focus 1 (one line)
    23.3 ms   0.830  <- ring       23.3 ms   1.000  <- ring
    41.0 ms   0.613                64.1 ms   0.634  <- ring
    64.1 ms   0.526  <- ring      136.1 ms   0.707  <- ring
    72.2 ms   0.829               263.4 ms   0.654  <- ring
   113.0 ms   0.683               286.6 ms   0.367  <- lap 2
   127.4 ms   1.000               327.4 ms   0.232  <- lap 2
   136.1 ms   0.586  <- ring      399.4 ms   0.259  <- lap 2
```

At full focus only the cumulative sums survive, 23.3, 64.1, 136.1 and 263.4 ms, each at its own pan position, and the whole pattern repeats once per 263.4 ms lap.

The sums are of loop lengths, not of the bare line delays: a hop costs the line's delay and its diffuser chain, and the chain is travelled even at zero diffusion ([`primitives/allpass/README.md`](crates/dsp-core/src/primitives/allpass/README.md)), which is worth a fraction of a millisecond a hop and nothing at all in the amplitudes.

The control is continuous rather than a mode, and it is safe to sweep for the same reason per-line pan is: the input vector is applied once per sample on the way in, never inside the feedback loop, so it cannot move the decay time or threaten stability. A test asserts the decay rate holds across the sweep, and the gains are bit-exact 1.0 at zero. Injected energy is held constant, so the control changes where the signal enters and not how loud the result is.

Density does not drive it: where the signal enters is a routing choice, not a point on the delay-to-cloud journey. See it for yourself with:

```powershell
cargo run --release -p dsp-measure --bin topology
```

## Licensing

`dsp-core`, `dsp-measure` and `xtask` are MIT OR Apache-2.0. The plugin crate is **GPL-3.0-or-later**, and not by choice: `nice-plug` is ISC, as `nih-plug` was, but its VST3 export path links Steinberg's GPL-licensed VST3 interfaces, so anything built through it inherits that. The CLAP build links none of it and carries no such restriction, which is why it is the one to reach for if the licence matters to you.
