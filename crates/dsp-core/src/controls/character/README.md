# character

One discrete choice of medium and one continuous amount of it. `spine.rs` is the spine, `block.rs` is the in-loop chain and its order, and the rest is one file per device: `tape`, `bbd`, `digital`, `tube` and `solid_state`. The last two share their drive stage, which is `amp.rs`; what is in their own files is the five constants each, and the physics those come from.

Everything here is a nonlinear or lo-fi stage placed **inside** the feedback path, which is the decision the whole folder rests on.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### What the loop does to a quantiser, and what it does not do to a saturator

An output quantiser adds an error bounded by half a step to whatever reaches it, so its noise energy is flat from the first repeat whatever the signal does. In the loop each pass's error is written into the delay, read back and re-quantised, so the errors sum as independent contributions through a loop of gain `g` and reach a plateau of

```text
    1 / (1 - g^2)
```

above one pass's worth. That is the grain rising to meet a decaying tail, and no output quantiser can imitate it at any setting.

A **saturator** in the same position does not behave that way, which is the opposite of the intuition. A compressive curve distorts in proportion to level, so a decaying echo gets *more* linear every pass, measured from 0.435 down to 0.340. What the placement buys for a saturator is the bounded loop: the shaper's own ceiling is what earns feedback past unity, where at 1.5 over forty repeats a linear loop would reach 1e7 and this settles at 1.338.

Rounding is worse than it looks. One step fed back at any gain above 0.5 rounds straight back to one step, which is a limit cycle, so a 4-bit tail sits at its last step for ever. Truncation has a deadband instead, and a deadband decays.

### A hold creates images that no filter in front of it can remove

A zero-order hold of duration `T = F / fs` is a resampler followed by a rectangular pulse, so its output spectrum is the held sequence repeated at every multiple of `fs / F`, each copy weighted by

```text
    |sinc(f T)| = |sin(pi f T) / (pi f T)|
```

Those images do not exist until the hold creates them, so an anti-alias filter in front cannot touch them however steep it is. The envelope nulls exactly at the hold rate, so what is actually heard is the pair of sidebands around the first image at `fs/F ± f0`, which the measured peaks match to a few hertz against a tail peaking near 428 Hz:

```text
 downsample   fs/F       fs/F - 428   measured peak
       2.00   24000 Hz      23572 Hz       23572 Hz
       3.03   15842 Hz      15414 Hz       15416 Hz
       4.00   12000 Hz      11572 Hz       11572 Hz
```

Not the fold point and not the filter corner, both of which sit at *half* these figures. Decimation needs a filter before the hold **and** a reconstruction filter after it, and in a feedback loop that matters more than in a real device, because without it every pass adds another set of images to the ones already circulating.

### A play operator, and why three of them

A Prandtl-Ishlinskii operator is a weighted sum of elementary *play* (backlash) hysterons. One hysteron of band width `r` is two compares:

```text
    y[n] = clamp(y[n-1], x[n] - r, x[n] + r)
```

so the output is dragged along by the input and stands exactly still inside a band of width `r`. The standing still is the memory, and superposing a few of different widths gives genuine nested minor loops for a fixed, countable cost: no iteration, no solver, no signal-dependent work.

Three, because that is where the loop stops changing shape. Two leaves a visible corner where the wider operator breaks away, and four measures the same loop area as three to within the figure `--bin character` prints.

The band is a fraction of the signal's own recent excursion rather than a constant. A fixed band is a gate: a signal smaller than `r` never moves the output at all, so a tail that walks into one simply stops, and the width would scale with the Character knob. Real media do not do that, being AC biased precisely so the origin is not a coercive threshold. A proportional band makes the loops self-similar, halving with the input, which is what a Preisach medium does under nested minor loops. The cost is that a settled sine comes out `width * mean_width` down, which `Hysteresis::process` normalises back out so hysteresis is not a decay control.

### Area is not hysteresis; rate independence is

A minimum-phase filter also puts the output out of step with the input, and an ellipse encloses an area as surely as a loop does. What separates memory from phase shift is how the area behaves with frequency: measured at 20 Hz, 100 Hz, 500 Hz and 2 kHz, the decimator's area grows 65-fold, the amplifiers' shrink about a hundredfold, and tape's stays within 1 % of -0.46.

### What makes two amplifiers different in measurable terms

A triode stage is single ended, so its two halves see different curvature and the distortion is mostly **second** order. A push-pull output stage cancels the even orders and clips both halves alike, so it leads on the **third**. Modelled by driving one half harder and scaling it back, which leaves the small-signal gain at 1 on both halves while they saturate at different levels; measured at 220 Hz, the valve's second harmonic runs 30 dB above the transistor's at every drive.

Drive a triode past grid conduction and the coupling capacitor charges, moving the operating point away from where the signal sits, then drains through the grid leak over tens of milliseconds. That is blocking distortion, and it is why a valve stage pushed hard goes momentarily quiet and loose after a transient instead of simply louder: measured 4.9 dB down on a 20 mV probe immediately after a loud passage, still 1.1 dB down 30 ms later. The transistor stage has no equivalent accumulation.

## References

- Jiles and Atherton, "Theory of ferromagnetic hysteresis", Journal of Magnetism and Magnetic Materials, 1986. The model every tape paper cites, and the one `DEAD-ENDS.md` rules out on cost.
- Chowdhury, "Real-Time Physical Modelling for Analog Tape Machines", DAFx, 2019. Jiles-Atherton at audio rate, with the solver this block cannot afford.
- Al Janaideh, Rakheja and Su, "A generalized Prandtl-Ishlinskii model for characterizing the hysteresis of smart actuators", Smart Materials and Structures, 2009. The play operator and its superposition.
- Pakarinen and Yeh, "A Review of Digital Techniques for Modeling Vacuum-Tube Guitar Amplifiers", Computer Music Journal, 2009. Grid conduction and blocking distortion.
- Oppenheim and Schafer, *Discrete-Time Signal Processing*. The zero-order hold's image spectrum.
- Widrow and Kollár, *Quantizing Noise*. Quantisation error as noise, and limit cycles in feedback.

## Decisions

### Place the character blocks inside the feedback loop

Every nonlinear and lo-fi stage could be placed after the delay or inside its feedback path. **The placement matters more than the block.** So: inside the loop, with a user switch (`Character In Loop`) to move it out.

A saturator after the delay squashes every repeat identically; inside, repeat *k* has passed the shaper *k* times. Quantisation is the case that cannot be faked outside at all, for the reason in the mathematics above, and `grain_in_the_loop_cannot_be_faked_outside_it` is the test. The converse is as load-bearing: an in-loop block processes only what is circulating, so at zero feedback there is nothing for one to process, and a chorus hears none of them until the placement is `Post`.

**Order within the block is fixed and load-bearing**: drive, then sample-and-hold, then quantise, which is a real converter chain's order. Decimating first makes the quantiser run at the reduced rate, which is what makes a low bit depth and a low sample rate sound like one device rather than two effects. The other order holds an already-quantised signal and smooths away the grain that was wanted.

### Decimation needs a reconstruction filter, not only anti-aliasing

The Lo-Fi Digital preset had an audible whistle in the quiet part of its tail, reported twice from dogfooding. The sample-rate reduction already had an anti-alias filter in front of it, so the obvious diagnosis was that the filter was too gentle, and no filter in front could have worked.

```text
  peak above 4 kHz     before      after
  frequency            15404 Hz    4963 Hz
  level                -104.0 dB   -125.0 dB
  relative to tail      -32.0 dB    -52.6 dB
```

With the matching 4th-order reconstruction filter after the hold, the image drops 20.6 dB and lands in the band where quantisation noise legitimately lives, now 70 to 77 dB down. `--bin lofi` is the measurement.


### A fractional hold is a line between latches, not a step

The Digital medium hissed at most of its amounts, reported from playing at about a third of the way up. It made no noise of its own: nothing with nothing played, and nothing left once a tail had died. It was in the signal, and it was gone at 50 %, where the hold factor `4^amount` is exactly 2.

At a factor that is not a whole number the step's images, at every multiple of `fs / factor`, fold back past the output's own Nyquist into the audible band, and some land below the reconstruction filter's corner where nothing removes them. At 1.62 the second image folds to 0.235 of the sample rate, about 11 kHz, under a corner at 14.8. At a whole factor the images fold onto one another above the corner, which is why 2 and 4 were always clean and why the whistle work above, measured at 2, 3.03 and 4, never saw this.

A line between the last two latches weights the same images by sinc squared, which nulls at the image centres, so a note's sidebands there all but vanish. Each latch is also read at its own instant rather than on the sample after it. `--bin hiss`, a 440 Hz note held at -12 dBFS through 35 % feedback, broadband above 4 kHz against the output:

```text
  amount   factor   step      line
    20 %    1.32    -43.6 dB  -84.7 dB
    35 %    1.62    -47.9 dB  -91.7 dB
    50 %    2.00    -99.1 dB  -99.1 dB
    70 %    2.64    -47.4 dB  -79.9 dB
```

`--bin lofi` agrees on the quiet part of a tail: 17 to 39 dB less above 4 kHz at the fractional amounts, unchanged at a factor of 4. What is left at the low levels is the word length, which is meant to be there.

The cost is a reduced sample of delay inside the loop, a fraction of a millisecond, and the line's own droop on top of the step's. The tables in `--bin character` that find what a block adds by subtracting a clean run count both, so Digital's figures there moved without anything having been added: its noise by source, the companding control and its hysteresis area.
### Character is a flavour and an amount, not one axis

The project opened by asking whether analog, tape and digital delay could be points on one continuous axis, the way density is one axis over six structural settings. **They cannot.** It is one discrete choice of flavour plus one continuous amount, clean at zero for all of them.

Density works as an axis because its ends differ in **degree**: more lines, more scatter, more diffusion. These differ in **kind**. A bucket brigade has no quantiser, a digital rack has no clock-coupled filter, tape has neither and has wow that neither has. A line through all three would spend its middle on eight-bit bucket brigades, which is not a device anyone has heard.

The amount axis is fitted per flavour, and the flavour decides which blocks the axis drives at all. A test asserts each flavour touches only the blocks its medium has, so if they ever blur the discrete dimension will say so.

This is the clearest case in the project of a macro being the wrong shape for a problem, and it is kept because the question recurs: **the answer for density is not the answer for everything that has three settings.**

### An amplifier is a device on the character axis, not a second control

Two more variants on the existing `Flavour` axis, `Tube` and `SolidState`, and nothing else. No second drive control, no second signal path, no mode switch. `Clean` is not a variant, because every flavour is already clean at amount zero and that is the one point they share.

An amplifier is a medium in exactly the sense the other three are: a thing the signal passes through that has blocks the others do not, and one axis of how hard it is being worked. A second Drive control would be a second thing to automate, a second thing for every preset to carry and a second place in the chain to maintain, and ADR-0029 wants a structural obstruction before any of that. What makes the two amplifiers different in measurable terms is in the mathematics above.

The plugins' mirror enumeration is `Device` rather than `DelayFlavour`, because two of its five members are amplifiers rather than storage media and none of them is a property of the delay. The host-facing parameter id stays `dflav`, so no saved session moves.

**What this is not: the drive and recovery stages around a tank.** Those bookend a spring tank, a driver seeing the dry input and a recovery stage amplifying what comes back off it. The difference is placement rather than flavour, and the recovery stage is the interesting one, being a high-gain stage amplifying a very small signal. Character's blocks are in a feedback loop instead. That pair is built in `../../instrument/tank/README.md`, which settles it as one block in two placements.

### Tape hysteresis is a superposition of play operators

Three hysterons in parallel with evenly spaced band widths and equal weights, followed by the existing drive stage, with the band a fraction of the signal's own recent excursion. The arithmetic and the choice of three are in the mathematics above.

Hysteresis was originally left out rather than faked, on the argument that a real treatment needs a model with memory and that the usual shortcut, frequency-dependent saturation, is a waveshaper in costume with no measurable claim the drive block does not already make. **That argument about the shortcut is still right.** What changed is that the Character blocks became audible for the first time on the Modulation front end, and the flavours were thin once anyone could hear them.

The drive stage's saturator is shared (`soft_knee`), because tape, the plain drive and both amplifiers want the same linear-then-`tanh` curve with its ceiling at full scale.
