# Claude

# Spring

A spring tank and the amplifier it sits in. Four controls, because that is about how many
things there are to do to a tank.

## Why it is not the Reverb plugin with a preset

Every delay line in the reverb has **constant** group delay: a delay plus a damping filter
delays all frequencies equally, and `--bin groupdelay` measures the network as a flat mean
with a large spread — a diffuse field, where energy arrives at all delays at every
frequency about equally. A helical spring does the opposite. Group velocity depends on
frequency, so an impulse arrives spread out by frequency: a chirp, the boing, rather than
an impulse.

No coefficient of that network reaches this, because dispersion is a different operator
rather than a setting. Issue #11 is the argument; `--bin spring` is the measurement.

## There are two chirps, and the first build made the wrong one

A real spring's impulse response holds **two** chirp series:

- The **main** one exists only below a transition frequency `fC`, and its group delay has
  a maximum *at* `fC`. Low frequencies arrive first, so the chirp **ascends**. This is the
  drip — the sound anyone means by "spring reverb".
- The **second** is wideband, with maximum group delay at low frequencies falling as
  frequency rises, so it **descends**. It sits at least 30 dB below the first, far enough
  down that the literature treats discarding it as a reasonable economy.

The first build here made the second one and called it the effect. Play-testing caught it
before any measurement did: it sounded smeared rather than springy, because the
characteristic chirp was simply absent.

## The section is a stretched allpass, not a plain one

The diffuser is the wrong primitive, for the reason it always was: `SchroederAllpass` sets
its phase by a delay length, so its notches sit evenly at `fs/M`, and cascading more makes
a denser comb rather than a graded delay-against-frequency. Issue #11's suggested route
through `DIFFUSERS_PER_LINE` does not reach a spring however long it is made.

But the first fix — a graded cascade of plain first-order `LatticeAllpass` sections — was
wrong in a subtler way. A plain first-order allpass has group delay that falls
monotonically from one end of the band to the other. A cascade of them can only slide an
impulse one way across the whole spectrum, which is exactly the second, quiet chirp. **An
interior maximum is not a shape it has at any length or coefficient.**

`StretchedAllpass` is the section that does have one. Its unit delay is `k` samples long:

```text
         a + z^-k
 H(z) = ----------
        1 + a z^-k
```

That folds the first-order curve into `k` lobes between DC and Nyquist, putting a
group-delay maximum at an interior frequency. The first lobe lands at `fs / 2k`, so
`k = fs / 2fC` places the transition. The higher lobes are real and audible, which is why
the cascade is paired with a lowpass at the same frequency — the filter is structural, not
decoration.

So nothing in the FDN changes, which also keeps a hundred sections per line out of the
structure Lab, Delay and Reverb share.

## Sections buy length, the coefficient buys sharpness

Measured one pass through the cascade, arrival of each band's energy in ms:

| sections | coeff | 300 Hz | 1 kHz | 2 kHz | 3 kHz | 4.2 kHz | 8 kHz |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 25 | 0.72 | 1.8 | 1.8 | 2.1 | 2.7 | 8.1 | 1.9 |
| 100 | 0.40 | 6.0 | 6.4 | 7.9 | 11.7 | 21.6 | 7.1 |
| 100 | 0.72 | 3.2 | 3.4 | 4.3 | 7.0 | 28.4 | 3.8 |
| 100 | 0.85 | 2.4 | 2.5 | 3.0 | 4.6 | 23.2 | 2.7 |

Every row climbs to the transition and drops past it. Chirp length — latest band minus
earliest — goes 4.9 ms at 25 sections to 25.2 ms at 100, at the tuned coefficient.

The coefficient is **not** a depth control, which is what the first version of this
section claimed and a test disproved. A first-order allpass has group delay
`(1-a²)/(1+2a·cos ω+a²)`, tending to `(1-a)/(1+a)` at low frequencies and `(1+a)/(1-a)` at
the lobe edge — so raising it *trades the skirt for the peak*. At 3 kHz, going from 0.4 to
0.85 shortens the delay from 11.7 ms to 4.6 ms while sharpening the crest. It controls how
sharp the drip is, not how long. 0.72 gives the longest chirp of the three — and the
ship value is 0.55 anyway, for the reason the next section gives.

## The loop filter must not sit on the band that chirps

The drip lives at the transition frequency, because that is where the group delay peaks.
The first build put a one-pole lowpass at exactly that frequency, **inside the feedback
loop**. Per traversal, at 4.2 kHz:

| loop filter | cost per pass at 4.2 kHz |
| --- | --- |
| one-pole at fC | −2.4 dB |
| second-order above fC | −0.6 dB |

Against the 1.9 dB a pass that feedback of 0.8 already costs, the old filter roughly
doubled the decay rate *in the chirp band only*. The drip was gone by the eighth pass
while the low end rang past the twenty-fourth: the tail outlived the spring. Play-testing
described it as only being right with everything maxed, which is what running out of drip
sounds like.

Two jobs want opposite slopes here. The lobes the stretched cascade repeats above fC want
suppressing hard; the band below wants leaving alone. 12 dB an octave starting above fC
does both, where 6 dB an octave starting at fC did neither. Counting echoes whose chirp
band is still within 30 dB of the loudest: **12 drips became 21**, for no cost but where
the corner sits.

The corner follows the *achieved* transition rather than the requested one. The stretch is
whole samples, so a profile asking for 4.4 kHz lands at 4.8; placing the filter off the
request put it 540 Hz low and cost four of those drips for nothing.

## More sections are not the answer

The obvious lever is a longer cascade. Measured at a 37 ms spring, so the gap between
echoes is 37 ms:

| sections | chirp length | drips | chirp ÷ gap |
| --- | --- | --- | --- |
| 25 | 6.3 ms | 8 | 0.17 |
| 50 | 12.6 ms | 10 | 0.34 |
| 100 | 25.2 ms | 21 | 0.68 |
| 128 | 32.3 ms | 22 | 0.87 |

Chirp length grows straight with sections; the drip count does not. Going 50 → 100 buys
eleven drips. Twenty-eight more on top of that buys one. Past about two thirds of the gap
each chirp is still sounding when the next arrives, so what is bought after that is
overlap rather than drip — and a hundred is where it turns, which is also the figure the
literature uses.

## The sharpest cascade is not the best one

Play-testing heard high frequencies accumulating around 4.8 kHz as harshness, in two
successive builds. 4.8 kHz is the transition, and the cause is structural rather than a
resonance.

A feedback loop decays per **traversal**. Dispersion makes the traversal time depend on
frequency, so decay per *second* is decay per trip times trips per second — and the loop
filter only reaches the first of those. Measured at the sharp cascade:

| band | loop time | trips/s | decay | per trip |
| --- | --- | --- | --- | --- |
| 2 kHz | 41.3 ms | 24.2 | 61.7 dB/s | 2.55 dB |
| 4 kHz | 57.7 ms | 17.3 | 49.2 dB/s | 2.84 dB |
| 4.8 kHz | 95.6 ms | 10.5 | 26.0 dB/s | 2.49 dB |

Decay per trip is near-constant, which is the loop gain and the filter behaving. Decay per
second is not: the transition goes round less than half as often as 2 kHz and so rings
about 2.3 times as long, left exposed after its neighbours have gone.

**The loop filter cannot fix this**, and measuring that was worth the trouble: sweeping its
corner from the transition to an octave above moved the drip from 12 to 21 and moved the
ring by less than half a decibel. A lowpass changes how much is lost per trip, not how many
trips happen.

The coefficient does, because it is what concentrates the group delay:

| coeff | 2 kHz | 4 kHz | 4.8 kHz | spread | chirp |
| --- | --- | --- | --- | --- | --- |
| 0.40 | 36 | 44 | 39 | 8 | 15.6 ms |
| **0.55** | 40 | 45 | 34 | **11** | 21.6 ms |
| 0.72 | 62 | 49 | 26 | 36 | 25.2 ms |

0.55 cuts the imbalance from 36 to 11 dB/s for 14% of the chirp length, and the bump in the
tail goes with it: 4.8 kHz measured +1.9 dB above the band average and a local peak, and now
measures −9.4 dB on a curve that falls monotonically.

Flattening the cascade costs drips, and feedback buys them back — 0.78 → 0.86 takes 15 back
to 20. That spend was not available before. Feedback multiplies whatever per-trip difference
is left, so with a sharp cascade it bought a louder ring rather than a longer drip. The
build that was called harsh measured 21 drips against a spread of 36; this one measures 20
against 16.

## What is not modelled

The second, descending, wideband series is absent — named here so its absence is a
decision rather than an oversight.

The stretch is a whole number of samples, so `fC` lands on a grid: 4.8 kHz or 4.0 kHz at
48 kHz, not the 4.4 kHz asked for. A fractional stretch needs an interpolating allpass
inside the section, and is the obvious next refinement.

## Dual mono: one tank per channel

A tank in an amplifier is mono in and mono out — one driver, one pickup. This runs **two
of them**, one per channel, which is two amplifiers standing side by side rather than one
tank shared between the speakers.

The first build summed the input to a single tank and panned its three springs apart for
width. That was wrong for the instrument this is named after. A guitar part is mono, and
summing then spreading meant it came back wide, which no amplifier does. The width was
also the same picture whatever you played, because it came from where the springs were
placed rather than from the signal.

Dual mono gives the behaviour the name promises:

- **A mono source comes back mono.** Both channels run identical lengths and never meet,
  so identical inputs give bit-identical outputs. A test asserts that exactly, with no
  tolerance, because a tolerance would hide the stray cross-channel term it exists to
  catch.
- **A stereo source keeps its own image.** Neither side is mixed into the other at any
  point, so what arrives apart stays apart.

Both channels run the *same* lengths on purpose. Detuning them would make a mono source
come back stereo, which is the thing this change was made to stop.

### Three springs, at lengths that do not line up

A real tank has two or three, cut to lengths that are not simple ratios of each other, so
their mode series do not coincide and the tank does not ring on a pitch of its own. The
set here is Accutronics-style long-decay. **Size** scales all three together, in both
channels; that is the whole of what a bigger tank is.

### What it costs

Twice the springs, and the dispersion cascade is the expensive part of a spring — sixty-
four first-order sections each, three springs, two channels, so three hundred and eighty-
four sections a sample. Measured: **950 ns a stereo frame, about 4.6% of one core at
48 kHz**. That is the whole of the cost; nothing else in the chain doubled.

## Emphasis is one knob, and where it sits is the point

Pre-emphasis lifts the top before the tank, de-emphasis puts it back after. Two things at
once. It buries the tank's own hiss under the matching cut on the way out — the reason
real circuits do it — and because the lift lands *before* the driver, a bright transient
hits the nonlinearity harder than its level alone would suggest. The emphasis knob is also
how sharply the tank cracks.

The pair is exactly flat at DC, where the shelf's one-pole is at unity and the reciprocal
gains cancel outright, and exactly a wire at zero tilt. It is **not** flat at the top: a
one-pole is still passing a few per cent at Nyquist, so the two shelves go on interacting
and the round trip measures about a tenth out at full tilt. A decibel of tilt at the top
of a tank that stops at 4.5 kHz anyway is not the thing anyone will hear, so the knob keeps
its single control and the cost is stated rather than hidden.

## There is no decay control

A spring rings for as long as a spring rings. Decay here is a consequence of the
structure — the lengths, the feedback, the damping — and a knob for it would be a control
over something the tank already decides. A test says so, because the temptation to add one
is real.

## Still open

**Clank** — the nonlinear rattle of a spring struck hard is a separate structural toggle,
which issue #11 assigns it, like tape hysteresis under ADR-0029. The drive gets part of
the way there through the amplifier stages; the spring's own rattle is not modelled.

**A fractional transition.** `fC` sits on a whole-sample grid, so it cannot be tuned
between 4.0 and 4.8 kHz at 48 kHz. An interpolating allpass inside the section would free
it, and would also make the transition a control rather than a constant.

**The second chirp series.** Absent, deliberately. Adding it back means a second parallel
loop, which is most of the cost of the first for something 30 dB down.
