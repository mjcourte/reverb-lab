# front: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what the suite is and how the pages are organised; a front end's own page is the standing description of that plugin.

### Keeping the Delay as a view of the engine

**The idea.** Hold the continuum and tail groups at their delay defaults and leave the plugin composing the shared engine. It is a far smaller diff.

**Why it is closed.** It keeps a front end carrying an FDN it can never use, and the parameter count goes up rather than down: five hidden groups, forty parameters, held at their defaults for the life of the instance. The premise that forced the view, a delay-family preset that runs entirely on the network, no longer holds.

### A single Reverb Out knob on the Delay

**The idea.** Keep the network dial-able behind the repeats, which would have kept all twelve delay-family presets playable unchanged.

**Why it is closed.** One reverb control with nothing to shape it is a worse answer than either end. A half-measure here leaves the panel claiming a tail it cannot describe.

### Exposing all six of `Tap`'s fields in the grid

**The idea.** The grid shows four of six, so show the rest.

**Why it is closed.** Twenty-four parameters against sixteen, and the two left out have no echo-train meaning. They can be added without moving anything if a sound asks for them.

### One wider engine instead of two tap engines

**The idea.** `StereoDelay` already has two lines, so open it up: two times and eight taps on the structure that already exists.

**Why it is closed.** It is exactly the shape the Dual/Multitap split measured and rejected, and growing the grid does not change the arithmetic (`dsp-core/src/effects/stereo_delay/README.md`): more rows of positions that stop being positions is a worse grid, not a bigger one.

### Two independent times and a tap grid on one panel

**The idea.** `StereoDelay` holds the taps as extra reads on each line, so the Dual Delay can carry Time L, Time R and a four-tap grid at once.

**Why it is closed.** Both are supported; both being *useful* at once is not. A tap's read position is per channel and its image is not, so at two different times every tap arrives twice from one point in the image (`dsp-core/src/effects/stereo_delay/README.md`). That is a smear, not a layout. Holding the two times equal is the fix, and that is what the Multitap is.

### A four-way channel menu on the Dual Delay

**The idea.** One Input selector deciding whether the channels are summed, how wide the output sits, and whether the lines are independent.

**Why it is closed.** Three of those four facts are controls the panel already carries: width is the two times and the cross-feed pair, independence is cross-feed at zero. A menu that silently zeroes a dial in another box is the fault the Multitap's cross-feed record is also about. What is left is the one fact nothing else says, whether the two incoming channels are summed.

### The phaser as a setting of the Modulation structure

**The idea.** Chorus, vibrato and flange are one swept delay, so let the allpass cascade be a fourth position on the same axis.

**Why it is closed.** A cascade is a different structure, not a setting of that one: its notches sit at an `arctan` phase condition rather than at the comb's odd harmonics, so no amount of sweeping one reaches the other (`dsp-core/src/effects/README.md`). ADR-0029 is the bar, and this clears it. The parameters moved to `front::phaser` with their ids unchanged.

### Each Mega engine's output into the other's input

**The idea.** The obvious cross-route between two tap engines.

**Why it is closed.** It diverges above a cross of about 0.4, which `--bin megacross` measured. The shipped control is a per-tap send weighed in the same normalising sum as the base read, so the two engines are a two-line matrix whose column sums are still Feedback; `--bin taproute` sweeps feedback to 1.5 and finds no setting that runs away.

**Re-run it with** `--bin megacross`, `--bin taproute`.

### In-loop character blocks on a chorus

**The idea.** The medium is in the feedback path, as it is for the reverb and the delay, so leave it there on every front end that has one.

**Why it is closed.** A chorus runs at zero feedback, so an in-loop block processes nothing: `in_loop_character_is_silent_when_nothing_circulates` measures the output change as *exactly* zero. Flavour and Character were inaudible on every Modulation preset but the two flanges while the panel presented them as what the wet signal sounds like. They are `Post` there, on the summed voices, and the medium's loss reaches the wet output as well as the loop.

### Putting the Mega's second engine behind a tab

**The idea.** Two six-row grids stack to most of two thousand points tall, so hide one.

**Why it is closed.** It hides half of a patch whose point is the relationship between the halves.

### Running the Mega's two engines in series

**The idea.** A chain is the other obvious pairing.

**Why it is closed.** It makes B a treatment of A's output rather than a second figure, which is a different effect and one the host already provides by putting two Multitaps in a row.

### Two medium boxes and two modulation boxes on the Mega

**The idea.** Apply the two-engine argument to the whole parameter group.

**Why it is closed.** That argument is about *times*. Two engines through one tape machine is an ordinary patch; two tap grids on one time is not. `Near and Far` is the case that decides it, and a bright figure in front of a dark one is a damping cutoff rather than a device.

### Hiding the Multitap's cross-feed rather than removing it

**The idea.** The control is dead on that plugin, so grey it out.

**Why it is closed.** A dial that looks disabled for a reason living in a different box is the fault the channel-menu record is about. The parameter id is gone and a test keeps it gone.

### A second signal path for the harmonic tremolo's band split

**The idea.** The real Brownface filters are not complementary, and the phase error between them is part of what it sounds like, so model the pair properly.

**Why it is closed.** Not closed as a sound, closed as a structure: `dsp-core/src/effects/README.md` is why a complementary split is what lets a band offset of zero be the plain tremolo *bit for bit* rather than one that has been through a filter pair and come back nearly unchanged. A control on the split itself reaches the colour without a second path, and ADR-0029 is the bar anything else has to clear.

## Retracted

### The Micropitch's offsets belong to the delay, not to the detuner

The argument was that the 12 and 18 ms the Micropitch preset also set are a delay's flavour rather than part of the effect, and the measurement backed it: a level 1 ms carrier reaches −7.7 dB of width against the shipped preset's −7.8, so the offset is not what makes it wide. That measurement stands and the conclusion drawn from it was too narrow. A few milliseconds of offset is a delay's flavour; a few hundred is a second take, and the detune is the only thing that stops two takes phasing. The offsets are the plugin's.

### A saturator in front of the gain must shrink the depth

The reasoning was written down before it was measured: a saturator flattens the loud half of the cycle, so the depth arrives smaller than it was asked for. At **full** depth it does not, because the trough is silence, a saturator cannot lift silence off zero, and the ratio of peak to trough is whatever it was. What it does do is lift the middle of the travel, so a cycle short of full depth arrives shallower than asked, and of the five media only the valve does it by an amount worth naming.

The other half of the same correction is that **how much any medium does is a fact about the level reaching it**. Every stage in a `Character` block is normalised to pass a quiet signal unchanged, so a quiet signal through the transistor amplifier at full character is within a few thousandths of a wire. That is a clipper with nothing to clip rather than a flavour that has collapsed, and it is why the Tremolo's distinctness test sends a loud signal and says so.

**Re-run it with** `--bin trem`.

### The reference line across the Tremolo scope moves with Shape and Skew

It was first drawn on that belief and the measurement said no. Every shape on the axis is odd about its zero crossings and the skew warp is odd about the same two points, so the oscillator averages zero at any shape and any skew; the gain law is affine in it, so the mean gain is `1 - depth/2` whatever those two are set to. **Bias is the one control that is not an odd operation, and it is the one that moves the line.** The other thing that moves it is Bands: with the halves apart the line is the average *across* them, and that it holds still while the curves swing is the whole of what a harmonic tremolo is.

**Re-run it with** `--bin trem`.


### Two lines are one when their writes agree, not only when their settings do

The Dual Delay feeds **both** lines the same signal unless the source is genuinely stereo. `Ping Pong` shipped centred because of that and was caught by ear; the guard written afterwards compares the four pairs a preset can differ in, times and offsets and feedbacks and cross-feeds, and calls a preset dual if any differ. `One Way Cross` differed in its cross-feeds, 0.0 and 1.0, and **was still mono.** It was found by ear, from a test bundle, exactly as `Ping Pong` had been.

The arithmetic that says why is in `dsp-core/src/effects/stereo_delay/README.md`: `c_l = 0, c_r = 1` satisfies `c_l + c_r == 1`, so it is the extreme case of the mono condition rather than an escape from it, which is why a guard reading parameters could not see it.

So the guard renders. `every_preset_measures_different_on_the_two_sides` plays an impulse through each preset from a **mono** source and requires the two outputs to differ by more than 1e-3 somewhere. The parameter check stays, because it names which pair to reach for; this one is what decides. `One Way Cross` gets two times, 360 and 540 ms, a different read being the only thing that can part the lines.

Found by ear twice, by a test never. **The lesson is narrow: a guard over a plugin's parameters is a guard over what someone thought the parameters meant.** The thing that is heard is samples, and samples are cheap to render in a test.

### The resolve reads the control, not the atomic beside it

`range_state` exists for the two time formatters, which are closures with no parameters to read. Resolving through it made every millisecond played depend on something else having refreshed it first, and it cost a preset in exactly that way: `Circular Delays` asks for 876 ms on the Long range and landed at 175 ms, which is the same fraction of Short, with the knob reading 876 throughout. The test leaves the atomic deliberately wrong.

### Two lines in front of the tank as the Reverb's early section

**The idea.** The Reverb holds a twenty-two parameter stereo delay and draws none of it, so give it an early column: two lines reading once each, with offsets, feedback, cross-feed and damping, which is the stage `Engine` already runs. No DSP change, panel and preset work only. The bar was that a room, a hall and a plate measure apart from each other through it and that a reader can hear which is which.

**Why it is closed.** It shifts the three names rather than spreading them. Measured as mean normalised echo density over the first eighty milliseconds, at three time layouts a name with the whole spread beside the mean:

```text
  preset   case                0-80 ms            30-100            mixing
  Room     tail alone            0.661             0.723               218
  Room     early, in band        0.386 +-0.026     0.598 +-0.028       201 +-85
  Room     early, as wanted      0.399 +-0.035     0.653 +-0.081       228 +-30
  Plate    tail alone            0.805             0.962                48
  Plate    early, in band        0.514 +-0.004     0.732 +-0.036       112 +-40
  Plate    early, as wanted      0.731 +-0.025     0.959 +-0.015        59 +-20
  Hall     tail alone            0.475             0.630               118
  Hall     early, in band        0.167 +-0.113     0.337 +-0.061       161 +-85
```

The tank alone already orders the three at gaps of 0.186 and 0.144. With the early stage every row falls by about 0.29 and the gaps come to 0.219 and 0.128, so the stage adds an early pattern without making a room measure more like a room and less like a hall. **Mixing time separates them not at all**: 201 +-85, 161 +-85 and 112 +-40 overlap, so one of the two metrics the question was posed in has nothing to say.

Two further findings, each worth more than the headline.

**The time control floors at 20 ms** and only the plate is held by it, `units.rs` naming the band and saying why it starts there. The plate's own figures are what settle that: at the times it wants, below the band, it measures 0.731 against its tail alone's 0.805 and mixes in 59 ms against 48, both inside the spread. **What the floor blocks is a pattern the plate did not want.** A room measures the same in band and below it.

**Lowering the band is not the cheap change it looks.** `delay_time_l` is a plain 0.0 to 1.0 parameter and the band is applied downstream in the resolve, so the stored value is the normalised figure and moving the floor re-reads every saved session: a session holding 0.5 means 200 ms on today's band and 44.7 ms on a band starting at 1 ms, silently, on the Lab as much as the Reverb. `MAX_MOD_DEPTH_MS` is 60 ms and its own reasoning stops holding there too. A short early band would have to be a second pair of ids, not a wider one.

**The general lesson.** A stage the chain already runs is not thereby a stage a panel is owed. `dsp-core/src/instrument/DEAD-ENDS.md` says a stage earns its place in a shared chain from the panels that draw it; this is the same rule read from the other end, that a panel earns a column from what the column measures and not from what the chain happens to hold.

The gate was the other half of the same proposal and is not closed with it: that one is six controls over a stage the tank already is, and two named sounds in the catalogue were waiting on it.

**Re-run it with** `--bin early`, `--bin presets`.
