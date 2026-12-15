# ADR-0057: Tape hysteresis is a superposition of backlash operators, not a magnetic ODE

**Status** Accepted · **Date** 2026-12-15 · Supersedes the "tape hysteresis" alternative in
ADR-0007 and resolves item 3 of ADR-0029

## Context

ADR-0007 left tape hysteresis out rather than faked, on the argument that a real treatment
needs a magnetic model with memory and that the usual shortcut — frequency-dependent
saturation — is a waveshaper in costume with no measurable claim the drive block does not
already make. ADR-0029 listed it as a legitimate mode on the same grounds: a nonlinearity
with memory is a different operator, not a coefficient setting.

That argument about the shortcut is still right. What changed is that the Character blocks
turned out to be audible for the first time on the Modulation front end, and the flavours
were thin once anyone could hear them.

## Decision

A **Prandtl-Ishlinskii** operator: three elementary hysterons (backlash, or *play*) in
parallel with evenly spaced band widths and equal weights, followed by the existing drive
stage. The band width is a fraction of the signal's own recent excursion rather than a
constant.

## Why not Jiles-Atherton

It is the model every tape paper cites and it was the target. It is an anhysteretic
Langevin curve plus a differential equation for the irreversible part, and holding that
stable at audio rates needs a Newton or fourth-order Runge-Kutta step per sample. This
block runs inside a per-sample feedback loop, twice per frame, under a crate contract that
forbids unbounded iteration in `process`. An iteration count that depends on the signal is
not a cost you can budget for in an audio callback.

Prandtl-Ishlinskii is the other standard model, and it is what control engineering reaches
for when Preisach or Jiles-Atherton is too expensive to invert in the loop. A play operator
is two compares: the output is dragged along by the input and stands exactly still inside a
band of width `r`. The standing still is the memory, and superposing a few of them with
different widths gives genuine nested minor loops for a fixed and countable cost.

Three operators, because that is where the loop stops changing shape. Two leaves a visible
corner where the wider operator breaks away, and four measures the same loop area as three
to within the figure `--bin character` prints.

## Why the band follows the signal

A fixed band is a gate. A signal smaller than `r` never moves the output at all, so a
reverb tail that walks into one simply stops — the quantiser's deadband again (ADR-0022)
and worse, because the width would scale with the Character knob. Real media do not do that,
because they are AC-biased precisely so the origin is not a coercive threshold.

Making the band a fraction of the recent excursion makes the loops self-similar: halve the
input and the loop halves with it. A Preisach medium does the same thing under nested minor
loops, so the shortcut and the physics agree on this point even though they disagree about
the mechanism.

The cost is that a settled sine comes out `width * mean_width` down, which
`Hysteresis::process` normalises back out so that hysteresis is not a decay control.

## Evidence

`the_transfer_curve_encloses_an_area_which_no_waveshaper_can`,
`the_loops_are_self_similar_so_a_decaying_tail_is_never_gated`,
`a_settled_sine_comes_out_at_the_level_it_went_in`, and
`--bin character`'s rate-independence table.

**An enclosed area is not on its own a proof of hysteresis, and the first version of that
table claimed it was.** Every device had one. A minimum-phase filter also puts the output
out of step with the input, and an ellipse encloses an area as surely as a loop does — so
the decimator's lowpass and the valve's coupling capacitor both read as memory, which they
are. What separates them is the slope: measured at 20 Hz, 100 Hz, 500 Hz and 2 kHz, the
decimator's area grows 65-fold, the amplifiers' shrink about a hundredfold, and tape's
stays within 1 % of −0.46. Rate-independence is the claim; one frequency cannot make it.

Two measurement mistakes are recorded with the tests, because both produced a confident
wrong answer rather than a failure:

* The rectangle rule `y * (x - x_prev)` has a discretisation bias of
  `N A^2 (1 - cos w) / 2`, which at 100 Hz and 48 kHz is 0.021 per unit amplitude squared —
  the same sign as the effect and a third of its size, so a plain wire measured as
  hysteretic. The trapezoid telescopes to zero over a closed loop for any single-valued
  curve.
* Settling for a fixed number of cycles instead of a fixed time reads a half-charged
  envelope at the top of a frequency sweep. Tape's area fell 4.5-fold across the table for
  that reason alone — which is precisely the rate-dependence the table exists to rule out.

## Consequences

ADR-0029's third mode is now implemented, and it remains a mode under that record's own
test: a nonlinearity with memory is a different operator and not a coefficient, so it
belongs to the Tape flavour and to no other.

The drive stage's saturator is now shared (`soft_knee`), because tape, the plain drive and
both amplifiers of ADR-0058 all want the same linear-then-`tanh` curve with its ceiling at
full scale.
