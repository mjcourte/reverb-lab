# character

One discrete choice of medium and one continuous amount of it. `mod.rs` is the spine,
`block.rs` is the in-loop chain and its order, and the rest is one file per device: `tape`,
`valve`, `bbd`, `digital`.

Everything in this folder is a nonlinear or lo-fi stage placed **inside** the feedback path,
which is the decision the whole folder rests on.

## Decisions

### Place the character blocks inside the feedback loop

Every nonlinear and lo-fi stage — drive, bucket-brigade darkening, sample-and-hold,
quantisation — could be placed after the delay or inside its feedback path. **The placement
matters more than the block.** So: inside the loop, with a user switch
(`Character In Loop`) to move it out.

A saturator after the delay squashes every repeat identically. Inside, repeat *k* has passed
the shaper *k* times.

**Quantisation is the case that cannot be faked outside at all.** An output quantiser adds a
fixed-size error to a shrinking signal, so its noise is constant. In the loop, each pass's
error is written into the delay, read back and re-quantised, so noise accumulates across
repeats while the signal decays and the grain rises to meet the tail.
`grain_in_the_loop_cannot_be_faked_outside_it` is the test.

**Order within the block is fixed and load-bearing**: drive, then sample-and-hold, then
quantise — a real converter chain's order. Decimating first makes the quantiser run at the
reduced rate, which is what makes a low bit depth and a low sample rate sound like one device
rather than two effects. The other order holds an already-quantised signal and smooths away
the grain that was wanted.

### Decimation needs a reconstruction filter, not only anti-aliasing

The Lo-Fi Digital preset had an audible whistle in the quiet part of its tail, reported twice
from dogfooding. The sample-rate reduction already had an anti-alias filter in front of it, so
the obvious diagnosis was that the filter was too gentle. **A sample-and-hold needs a filter
before it and a reconstruction filter after it**, and only the first half had been built.

**A steeper anti-alias filter could never have worked, and this is the insight worth keeping:
a zero-order hold puts images of the signal at every multiple of the hold rate, and those
images do not exist until the hold creates them.** No filter in front can remove them. The
whistle was the first image, at `fs / factor` — 15.4 kHz at the preset's downsample of 3.03.
Aliasing and the filter corner both sit at half that frequency, so the measured peak ruled
them out rather than argument doing it.

```text
  peak above 4 kHz     before      after
  frequency            15404 Hz    4963 Hz
  level                -104.0 dB   -125.0 dB
  relative to tail      -32.0 dB    -52.6 dB
```

`the_hold_holds_for_as_long_as_it_says` had to be retired: reconstruction smooths the
staircase away, as it does in a real sampler, so run lengths are no longer observable at the
output. It was replaced by a test of the image itself, now 70-77 dB down. `--bin lofi` is the
measurement, and finding it took three attempts — ADR-0012 is why the first two reported
nothing.

### Character is a flavour and an amount, not one axis

The project opened by asking whether analog, tape and digital delay could be points on one
continuous axis, the way density is one axis over six structural settings. **They cannot.** It
is one discrete choice of flavour plus one continuous amount, clean at zero for all three.

Density works as an axis because its ends differ in **degree** — more lines, more scatter,
more diffusion. These differ in **kind**. A bucket brigade has no quantiser. A digital rack
has no clock-coupled filter. Tape has neither and has wow that neither has. A line through all
three would spend its middle on eight-bit bucket brigades, which is not a device anyone has
heard.

The amount axis is fitted per flavour, and the flavour decides which blocks the axis drives at
all. A test asserts each flavour touches only the blocks its medium has, so if they ever blur
the discrete dimension will say so.

This is the clearest case in the project of a macro being the wrong shape for a problem, and it
is kept because the question recurs: **the answer for density is not the answer for everything
that has three settings.**

### An amplifier is a device on the character axis, not a second control

Whether a drive-and-recovery character belongs on the reverb tanks — tube against solid state
against clean — is answered by two more variants on the existing `Flavour` axis, `Tube` and
`SolidState`, and nothing else. No second drive control, no second signal path, no mode switch.
`Clean` is not a variant, because every flavour is already clean at amount zero and that is the
one point they share.

An amplifier is a medium in exactly the sense the other three are: a thing the signal passes
through that has blocks the others do not have, and one axis of how hard it is being worked. A
second Drive control would be a second thing to automate, a second thing for every preset to
carry, and a second place in the chain to maintain — and ADR-0029 wants a structural obstruction
before any of that, not a convenience.

The two amplifiers differ in two measurable things and in nothing vague.

**Symmetry.** A triode stage is single-ended, so its two halves see different curvature and the
distortion is mostly second order. A push-pull transistor output stage cancels the even orders
and clips both halves alike. Modelled by driving one half harder and scaling it back, which
leaves the small-signal gain at 1 on both halves while they saturate at different levels.
Measured at 220 Hz: the valve's second harmonic runs 30 dB above the transistor's at every
drive, and the transistor leads on the third.

**Recovery.** Drive a triode past grid conduction and the coupling capacitor charges, moving
the operating point away from where the signal sits; it drains through the grid leak over tens
of milliseconds. That is blocking distortion, and it is why a valve stage pushed hard goes
momentarily quiet and loose after a transient instead of simply louder. Measured: 4.9 dB down
on a 20 mV probe immediately after a loud passage, still 1.1 dB down 30 ms later. The transistor
stage has no equivalent accumulation.

The plugins' mirror enumeration is no longer the delay's: `DelayFlavour` is now `Device`,
because two of its five members are amplifiers rather than storage media and none of them is a
property of the delay. The host-facing parameter id stays `dflav`, so no saved session moves.

**What this is not: the drive and recovery stages around a tank.** The question's own words
were about the gain stages that *bookend* a spring tank in a guitar amp — a driver into the
tank's transducer and a recovery stage amplifying what comes back off it. The difference is
placement, not flavour: a bookending pair is two instances of a block in two positions in series
with the reverb, where the driver sees the dry input and the recovery stage sees the tail, and
the recovery stage is the interesting one, because it is a high-gain stage amplifying a very
small signal. Character's blocks are in a feedback loop instead. That pair is built in
`../../instrument/README.md`, which settles it as one block in two placements.

### Tape hysteresis is a superposition of backlash operators, not a magnetic ODE

Tape hysteresis was originally left out rather than faked, on the argument that a real
treatment needs a magnetic model with memory and that the usual shortcut — frequency-dependent
saturation — is a waveshaper in costume with no measurable claim the drive block does not
already make. **That argument about the shortcut is still right.** What changed is that the
Character blocks became audible for the first time on the Modulation front end, and the flavours
were thin once anyone could hear them.

So: a **Prandtl-Ishlinskii** operator — three elementary hysterons (backlash, or *play*) in
parallel with evenly spaced band widths and equal weights, followed by the existing drive stage.
The band width is a fraction of the signal's own recent excursion rather than a constant.

**Why not Jiles-Atherton.** It is the model every tape paper cites and it was the target. It is
an anhysteretic Langevin curve plus a differential equation for the irreversible part, and
holding that stable at audio rates needs a Newton or fourth-order Runge-Kutta step per sample.
This block runs inside a per-sample feedback loop, twice per frame, under a crate contract that
forbids unbounded iteration in `process`. **An iteration count that depends on the signal is not
a cost you can budget for in an audio callback.**

Prandtl-Ishlinskii is the other standard model, and it is what control engineering reaches for
when Preisach or Jiles-Atherton is too expensive to invert in the loop. A play operator is two
compares: the output is dragged along by the input and stands exactly still inside a band of
width `r`. The standing still is the memory, and superposing a few of them with different widths
gives genuine nested minor loops for a fixed and countable cost. Three operators, because that is
where the loop stops changing shape — two leaves a visible corner where the wider operator breaks
away, and four measures the same loop area as three to within the figure `--bin character` prints.

**Why the band follows the signal.** A fixed band is a gate. A signal smaller than `r` never
moves the output at all, so a reverb tail that walks into one simply stops — the quantiser's
deadband again, and worse, because the width would scale with the Character knob. Real media do
not do that, because they are AC-biased precisely so the origin is not a coercive threshold.
Making the band a fraction of the recent excursion makes the loops self-similar: halve the input
and the loop halves with it. A Preisach medium does the same thing under nested minor loops, so
the shortcut and the physics agree on this point even though they disagree about the mechanism.
The cost is that a settled sine comes out `width * mean_width` down, which `Hysteresis::process`
normalises back out so that hysteresis is not a decay control.

The drive stage's saturator is shared (`soft_knee`), because tape, the plain drive and both
amplifiers want the same linear-then-`tanh` curve with its ceiling at full scale.

## Retracted

### In-loop saturation does not make distortion grow as the echo dies

The placement record above originally claimed it did — that distortion grows as the echo dies,
which is what a tape machine does and why a tape echo's last repeats are a dull thud rather than
a quiet copy. Measured, a compressive shaper distorts in proportion to level, so a decaying echo
gets *more* linear each pass: 0.435 falling to 0.340. **What the placement buys is the bounded
loop, not more distortion.** The quantisation argument stands; this part of the saturation
argument did not.

Two more the same measurement caught. Rounding in the quantiser is a limit cycle: one step fed
back at any gain above 0.5 rounds straight back to one step, so a 4-bit tail sat at 0.1125 for
ever — it truncates now and accepts a deadband. And an in-loop saturator bounds its own loop,
which is what earns feedback past unity: at 1.5 over forty repeats a linear loop would reach 1e7
and this settles at 1.338.

### An enclosed area is not on its own a proof of hysteresis

The first version of the hysteresis table claimed it was, and every device had one. A
minimum-phase filter also puts the output out of step with the input, and an ellipse encloses an
area as surely as a loop does — so the decimator's lowpass and the valve's coupling capacitor
both read as memory, which they are. What separates them is the slope: measured at 20 Hz, 100 Hz,
500 Hz and 2 kHz, the decimator's area grows 65-fold, the amplifiers' shrink about a
hundredfold, and tape's stays within 1 % of −0.46. **Rate-independence is the claim; one
frequency cannot make it.**

Two measurement mistakes go with it, because both produced a confident wrong answer rather than a
failure.

* The rectangle rule `y * (x - x_prev)` has a discretisation bias of
  `N A^2 (1 - cos w) / 2`, which at 100 Hz and 48 kHz is 0.021 per unit amplitude squared — the
  same sign as the effect and a third of its size, **so a plain wire measured as hysteretic**.
  The trapezoid telescopes to zero over a closed loop for any single-valued curve.
* Settling for a fixed number of cycles instead of a fixed time reads a half-charged envelope at
  the top of a frequency sweep. Tape's area fell 4.5-fold across the table for that reason alone
  — which is precisely the rate-dependence the table exists to rule out.

### A test asserting against an id that never existed passed vacuously

Renaming `DelayFlavour` to `Device` found a test asserting against `"dflavour"`, an id that has
never existed — so the Reverb panel's check that it does not expose the device selector had been
passing for nothing. It passes on the real id now.

### The lo-fi whistle was the hold, not the aliasing

Reported twice. The first round found the anti-alias filter in front of the decimator giving only
4 to 6 dB of suppression, replaced it with a 4th-order Butterworth worth 8.6 to 23 dB more, and
the noise was still there.

**The first measurement found nothing for a dull reason.** Taking the loudest bin in the quiet
window dutifully reported 428 Hz at every setting: the loudest thing in a decaying tail is the
tail. The complaint was about content a 6 kHz low-pass removes, so the search had to start above
the signal rather than at the peak. Above 4 kHz it tracked at once:

```text
 downsample   fs/F predicted   measured peak
       2.00            24000           23572
       3.03            15842           15416
       4.00            12000           11572
```

Not the fold point and not the filter corner, both of which sit at *half* these figures. The peak
is at `fs / factor`, the hold rate itself, because a zero-order hold puts images of the signal at
every multiple of its rate and the first one lands there. **The filter in front could never have
removed it: those images do not exist until the hold creates them.** Decimation needs an
anti-alias filter before and a reconstruction filter after, and only the first half had been
built. In a feedback loop that matters more than in a real device, because without it every pass
adds another set of images to the ones already circulating. With the matching 4th-order
reconstruction filter after the hold, the image at the preset's 3.03 drops 20.6 dB and lands in
the band where quantisation noise legitimately lives.

One test had to be retired for the right reason. `the_hold_holds_for_as_long_as_it_says` counted
runs of equal samples at the output, and reconstruction smooths the staircase away, exactly as it
does in a real sampler. The hold still holds; it is no longer visible there. What replaced it is
the consequence that is observable and matters more: the image at the hold rate is gone.
