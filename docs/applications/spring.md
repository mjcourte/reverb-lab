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

## The section is the lattice, not the diffuser

The obvious reading is that the per-line diffuser is already the building block and only
its count has to grow. It is not. A `SchroederAllpass` sets its phase by a delay length, so
its notches sit evenly at `fs/M` and there are hundreds of them; more of those make a
denser comb, not a graded delay-against-frequency. `LatticeAllpass` is the first-order
section whose single crossing a coefficient places, and a cascade of those is the standard
dispersive delay line. It arrived here for the phaser, which sweeps a short cascade; this
is the same section in quantity and standing still.

So nothing in the FDN changes, which also keeps a hundred sections per line out of the
structure Lab, Delay and Reverb all share.

## Quantity buys slope, grading buys more

Measured as the span from the 100–500 Hz band's mean group delay to the 8–16 kHz band's,
on the bare cascade:

| cascade | slope across the band |
| --- | --- |
| 4 sections uniform | 1.26 ms |
| 64 uniform | 5.04 ms |
| 128 uniform | 10.08 ms |
| 64 graded 300 Hz–6 kHz | 16.39 ms |

Four sections — what a reverb line carries — barely tilt it, which is the short-cascade
complaint in issue #11 measured rather than quoted. Grading sixty-four of them beats a
hundred and twenty-eight uniform ones, which is why the profile is the part worth
designing.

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

**The chirp's direction.** The cascade as profiled descends: the high end arrives first,
because it delays low frequencies more. That is believed right for a helical spring and it
is one sign to change if it is not.
