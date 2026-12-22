# character: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### Jiles-Atherton for tape hysteresis

**The idea.** It is the model every tape paper cites, and it was the target.

**Why it is closed.** It is an anhysteretic Langevin curve plus a differential equation for the irreversible part, and holding that stable at audio rates needs a Newton or fourth-order Runge-Kutta step per sample. This block runs inside a per-sample feedback loop, twice per frame, under a crate contract that forbids unbounded iteration in `process`. **An iteration count that depends on the signal is not a cost you can budget for in an audio callback.**

Prandtl-Ishlinskii is the other standard model, and it is what control engineering reaches for when Preisach or Jiles-Atherton is too expensive to invert in the loop. It buys nested minor loops for a fixed and countable cost.

### A steeper anti-alias filter for the lo-fi whistle

**The idea.** The decimator's anti-alias filter was giving only 4 to 6 dB of suppression, so replace it with something steeper.

**Why it is closed.** It was replaced, with a 4th-order Butterworth worth 8.6 to 23 dB more, and the noise was still there. A zero-order hold puts images of the signal at every multiple of the hold rate and those images do not exist until the hold creates them, so no filter in front can remove them (`README.md`). The fix is a reconstruction filter after the hold.

**Re-run it with** `--bin lofi`.


### Latching a fractional hold at its own instant, and stepping there

**The idea.** The Digital hiss at fractional hold factors was timing jitter: a hold of 1.62 samples latching on whole samples took every sample up to a sample late, and a jitter that size on a 440 Hz note predicts about -35 dB of noise. So read each latch at its true instant and blend the step into the sample it falls in.

**Why it is closed.** It made the hiss 5 dB worse, -47.9 to -42.9 dB above 4 kHz at 35 %. The noise was never the jitter but the step's own images folding back past Nyquist, and a step taken at the right instant images exactly as a step does. What fixed it was the line between latches (`README.md`), which keeps the exact instants.

**Re-run it with** `--bin hiss`.
### Frequency-dependent saturation as a stand-in for hysteresis

**The idea.** The usual shortcut: make the drive curve depend on frequency and call it tape.

**Why it is closed.** It is a waveshaper in costume, with no measurable claim the drive block does not already make. The claim worth making is rate independence of the loop area, which a frequency-dependent waveshaper cannot have by construction.

**Re-run it with** `--bin character`.

### Making character one continuous axis through three media

**The idea.** Density is one axis over six structural settings, so analog, tape and digital should be points on one axis too.

**Why it is closed.** Density's ends differ in degree; these differ in kind. A bucket brigade has no quantiser, a digital rack has no clock-coupled filter, tape has neither and has wow that neither has. A line through all three spends its middle on eight-bit bucket brigades, which is not a device anyone has heard.

### A second Drive control for the amplifier flavours

**The idea.** An amplifier has a drive control, so give it one.

**Why it is closed.** Every flavour is already clean at amount zero, so the amount axis is the drive control. A second one is a second thing to automate, a second thing for every preset to carry and a second place in the chain to maintain, which ADR-0029 wants a structural obstruction for rather than a convenience.

## Retracted

### In-loop saturation does not make distortion grow as the echo dies

The placement record originally claimed it did, which is what a tape machine does and why a tape echo's last repeats are a dull thud rather than a quiet copy. Measured, a compressive shaper distorts in proportion to level, so a decaying echo gets *more* linear each pass: 0.435 falling to 0.340. **What the placement buys for a saturator is the bounded loop, not more distortion.** The quantisation argument stands; this part of the saturation argument did not.

### An enclosed area is not on its own a proof of hysteresis

The first version of the hysteresis table claimed it was, and every device had one, because a minimum-phase filter also puts the output out of step with the input. Two measurement mistakes go with it, both of which produced a confident wrong answer rather than a failure.

- The rectangle rule `y * (x - x_prev)` has a discretisation bias of `N A^2 (1 - cos w) / 2`, which at 100 Hz and 48 kHz is 0.021 per unit amplitude squared: the same sign as the effect and a third of its size, **so a plain wire measured as hysteretic**. The trapezoid telescopes to zero over a closed loop for any single-valued curve.
- Settling for a fixed number of cycles instead of a fixed time reads a half-charged envelope at the top of a frequency sweep. Tape's area fell 4.5-fold across the table for that reason alone, which is precisely the rate dependence the table exists to rule out.

### A test asserting against an id that never existed

Renaming `DelayFlavour` to `Device` found a test asserting against `"dflavour"`, an id that has never existed, so the Reverb panel's check that it does not expose the device selector had been passing for nothing. It passes on the real id now.

### The first search for the lo-fi whistle found the tail

Taking the loudest bin in the quiet window dutifully reported 428 Hz at every setting: the loudest thing in a decaying tail is the tail. The complaint was about content a 6 kHz low-pass removes, so the search had to start above the signal rather than at the peak. Above 4 kHz it tracked at once, and the peaks are in `README.md`.

### A test that counted the hold's run lengths at the output

`the_hold_holds_for_as_long_as_it_says` counted runs of equal samples at the output, and reconstruction smooths the staircase away exactly as it does in a real sampler. The hold still holds; it is no longer visible there. What replaced it is the consequence that is observable and matters more: the image at the hold rate is gone.
