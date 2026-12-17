# dsp-plugins: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works. The panels have their own page in `src/editor/DEAD-ENDS.md`, the suite its own in `src/front/DEAD-ENDS.md`.

### Exposing the per-line elements as parameters

**The idea.** The network's per-line values are what a reverb actually is, so put them on the host.

**Why it is closed.** For 16 lines that is the matrix at 256, pan at 16, time at 16, character at 48 and modulation at 64: about 400 values. VST3 can carry them and no host UI can present them, and nobody tunes 400 values by ear. The rule that replaces it is expose the generators, not the elements, with per-line override as an escape hatch rather than as the interface.

### Promoting the macro-driven settings as absolute values

**The idea.** When an editor arrives, let the six structural settings the density spine drives become parameters of their own.

**Why it is closed, in advance.** An absolute value means the macro either stops working or silently fights the control. When the six become visible they should be **bipolar trims added to what the macro computes**, which keeps the macro primary and still makes "Plate, but less diffuse" expressible.

### `SmoothingStyle::Linear(ms)` on the density parameter

**The idea.** nice-plug already offers it, so use it.

**Why it is closed.** A fixed time makes the per-block step proportional to the jump, so the guarantee weakens exactly where the problem is worst (`README.md`). `Linear(200 ms)` reads 20.52 % of output RMS on a 0.35 jump against 15.77 % for one axis a second, and `Linear(50 ms)` reaches 65.05 %.

**Re-run it with** `--bin zipper`.

### Per-sample smoothing of the density axis

**The idea.** Every other parameter here is smoothed per sample.

**Why it is closed.** The spine resolves six structural settings, two of which rebuild per-line timing and the decay calibration. That is block work by construction.

### A slower rate limit than one axis a second

**The idea.** Half an axis a second measures better, 5.52 % to 6.62 % across the same four jumps.

**Why it is closed.** It takes 699 ms to cross a third of the axis. One a second was taken as the point where a nudge still reads as immediate, which is a judgement the measurement cannot make.

### `gatepos`, a menu for where the gate acts

**The idea.** The core carried the gate in two places, so the Lab drew a Position menu over them: off, into the effects, or across the wet output.

**Why it is closed.** The second place is closed in `dsp-core/src/dynamics/DEAD-ENDS.md`, and with one place left the menu is a bypass written as a list, over a block whose `Ratio` at 1:1 is already a wire. The gate's own control is the switch, as the ducker's Amount is.

**What it costs a saved patch.** `gatepos` is gone and `gaterat` now defaults to 1:1, so a patch saved with the gate off and the ratio left high loads with the gate in circuit. Nothing in the file says which of the two the player meant, the id that would have said it being the one removed.

### Solo in place, beside the mutes

**The idea.** The desk's pair: a mute and a solo on each half, with mute winning over solo on the same half.

**Why it is closed.** A mute on every send and every output says the same thing and more. What solo is for, hearing one path on its own, is every other path muted, and the feed matrix makes that reachable without a second control that can contradict the first.

### A preset note quoting a measured figure

**The idea.** A note is prose beside a preset, so let it say how the sound measures.

**Why it is closed.** Two of them did and both were wrong. Plate claimed it mixed in 72 ms and Hall in 412, "5.7x slower than Plate"; the pair were consistent with each other and with no measurement reproducible since, the landmark centres reading 52 and 102 ms and the settings rebuilt over `Fdn` and the density spine reading 48 and 118. Neither is the chain a preset actually describes. A figure in a note is user-visible, has no test behind it and ages silently, so a note may say what the preset is *set to* and nothing else, which is checkable against the preset beside it.

**The general lesson.** A bare "x" is forbidden because a ratio is a measurement: checking for "x slower" alone let "2.5x denser" through.

### Putting user presets beside the `.vst3`

**The idea.** It is where a good deal of plugin documentation still says to put them.

**Why it is closed.** On Windows the usual install path is under Program Files, not writable by the DAW, so every save would fail for most players on the platform most of them use. The two formats also install to different places from one build, so "beside the plugin" is not even one location.

### Storing normalised parameter values in a preset file

**The idea.** Parameters are normalised internally, so storing the normalised value is one less conversion.

**Why it is closed.** A normalised value only names a figure while its range stands, and the delay time range changed during this project, which would have moved every preset saved before it without any sign that anything had happened (`README.md`).

### Taking a preset's parameter list from `param_map`

**The idea.** It is what the host sees and what the wrapper's own state serialisation uses.

**Why it is closed.** The Reverb's `param_map` is deliberately smaller than what the plugin owns, holding the network shape and the gate in held groups invisible to the host. A preset built from the map would recall everything except the settings nobody can see.

### Sending held parameters through the host

**The idea.** Every other parameter is written that way, so be consistent.

**Why it is closed, and it is not a performance point.** The wrapper resolves a parameter to a host hash through the map the plugin exposed. A held parameter is not in it, so the call takes an unknown-parameter branch that is a debug assertion and otherwise does nothing: it is dropped in silence, and in a release build the only symptom is a preset that recalls incompletely.

### A preset picker per front end

**The idea.** Eleven plugins, eleven pickers, each drawn to fit its own panel.

**Why it is closed.** There is no per-plugin behaviour to justify a second copy, and copies rot separately: the Reverb's factory picker compared against a snapshot taken a frame too early and showed nothing for weeks.

### `serde` for the preset format

**The idea.** It is already in the tree.

**Why it is closed.** The format is a flat map of string to number with three header fields, and the reader takes what it recognises and ignores the rest. A derive would have brought a schema to keep in step with no parsing problem to solve.
