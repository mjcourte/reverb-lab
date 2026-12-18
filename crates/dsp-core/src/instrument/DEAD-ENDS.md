# instrument: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### A config struct covering every parameter of every component

**The idea.** The engine should take one settings struct, which is how the assembly was first proposed.

**Why it is closed.** It is a second copy of every component's parameters, kept in step by hand, and the engine does not need it to be measurable. Accessors hand out the pieces instead, and what the engine owns is the routing.

### Leaving the assembly in the plugin, and giving `dsp-measure` a dependency on it

**The idea.** The chain already existed in the plugin crate, so point the measure crate at it.

**Why it is closed.** It inverts the dependency shape the project is built on (ADR-0054) and drags a host contract and an editor into every measurement, and it would still be measuring the plugin's parameter plumbing rather than the chain. A trait both crates implement shares nothing except the name.

### A stage in the chain that no panel draws

**The idea.** The engine is the whole instrument, so every stage the suite can make belongs in it. A front end that does not draw one holds it at its default.

**Why it is closed.** A tremolo, a detuner and a tap spine sat in the chain while each shipped as a plugin of its own. Holding a group costs more than it looks: it is absent from `param_map`, so a wrapper never wakes its smoothers and they read zero for ever, which left the Reverb panel silent at every Mix setting until `wake_held_smoothers` was written to poke each by hand. Removing the three took fourteen settings out of `Settings`, four rows out of `Levels` and the ramp array, the Lab's held groups to none, and three groups and fourteen parameters off what the Reverb holds (`README.md`).

**The general lesson.** A stage earns its place in a shared chain from the panels that draw it, not from the suite being able to make the sound. Where one plugin owns a sound, the chain over components is where it goes.

**What has changed since.** The tremolo and the detuner are back, because the Lab draws them, and the lesson is why they came back that way: no front end holds a group for a stage it does not draw (`README.md`). The tap spine stays out.

**Re-run it with** `--bin trem`, `--bin presets`, `--bin chain`.

### A Reverb → Delay feed

**The idea.** Every stage feeds the ones after it, so complete the matrix.

**Why it is closed.** It closes a loop around both machines whose gain is the product of four controls, with no single place that bounds it (`README.md`). It is refused for want of a stability story, not for how it sounds, so it is re-openable by writing one.

### Setting the loop's losses to unity for freeze

**The idea.** Freeze is a decay of infinity, so ask for one.

**Why it is closed.** The per-pass decay gain is an exponential in each line's own loop length, so no single T60 makes all of them exactly 1.0 at once. The losses are bypassed instead.

### Leaving the read positions fractional while frozen

**The idea.** Freeze only needs the gains; the reads can stay where they are.

**Why it is closed.** A fractional read is an interpolation, which is a mild low-pass applied on every pass. Over a minute a fractional `size` lost 5.82 dB where an integer one drifted +0.06 dB. Rounding costs under a cent of pitch shift, once.

## Retracted

### Which side of a tremolo pulses deeper is a fact about the delay time

The tremolo once had two positions in the engine: ahead of the dry split, so the dry heard under the effects pulses with them, and on the effect feed alone. The first test asserted the obvious consequence, that with half the dry in the mix the position that also pulses the dry pulses deeper. **It failed**, by half as much again, the wrong way round.

The explanation is not about the positions. A tremolo in front of a delay sends a pulsing signal into it, and the repeat comes back a delay time later still pulsing. Where that lands against the tremolo's own cycle decides whether it reinforces the dry's pulse or fills its troughs, and at 50 ms against an 8 Hz tremolo it is 0.4 of a period, next to the null. Read now through a `Tremolo` feeding an `Engine`, which is the arrangement the suite ships, `mix` standing in for the two positions:

```text
  delay only          periods   mix 1.0   mix 0.5
    31.25 ms            0.25      0.984     0.967
    62.50 ms            0.50      0.501     0.200
   125.00 ms            1.00      0.999     0.999
   187.50 ms            1.50      0.619     0.231
   250.00 ms            2.00      0.999     0.999
```

**The ordering reverses twice inside one sweep**, and opening the network moves the figures again, a tail being a low-pass on the envelope. So the claim is measured where the delay time is the only thing varying, and `the_pulse_nulls_where_the_delay_is_half_a_tremolo_period` pins the reversal at one period and at half of one. Neither would have caught anything at 50 ms.

**The default operating point was the worst one available**, and the first number looked plausible enough to write a test around.

**Re-run it with** `--bin trem`.

### The distinctness line was three different answers depending on the draw

`--regions` reported distinctness from a single capture. Run against single layouts, the same shipped settings gave:

```text
 layout -0.06   Chamber and Plate too close
 layout  0.00   Room and Hall too close
 layout  0.03   Room and Hall too close
 layout  0.06   Room and Chamber, Room and Hall, Chamber and Plate
```

One capture, one verdict, and the verdict ranges from one pair to three, and not the same pair. **A tool that answers a yes-or-no question differently depending on an unobservable is not reporting a weak result, it is reporting a different thing each time.** Averaged over five mode layouts, one collision survives in four of five, and sub-majority near misses are printed rather than dropped, because "collides in two of five" is information.

The surviving collision points at the metric rather than at the regions. Room and Hall are an octave apart in size and 0.17 apart in density and still measure the same: echo density has no resolution left up there, mid 0.973 against 0.990 and late 1.004 against 1.002, so only the early window discriminates. Size and density also push mixing time in opposite directions, so 182 ms against 140 ms is two large effects nearly cancelling. Fix the measure before moving any landmark.

A later diffuser fix renamed the pair again, from Room and Hall to Ambience and Hall, which is a stronger argument for the measure being blind than either reading alone. **A verdict a bug fix elsewhere can rename was never a verdict about the landmarks.**
