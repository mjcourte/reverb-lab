# Tremolo

An oscillator on the gain, and the amplifier it drives.

The smallest chain in the suite and the one with the most oscillator: a `dsp_core::Tremolo`,
a `dsp_core::Character` block behind it, a dry path to blend against, and an output gain.
No FDN, no delay line, no feed matrix, and no parameters for any of them (ADR-0053).

Four named effects come out of it and none of them is a mode. Plain tremolo is the middle
of the panel; an auto-pan is the Stereo knob at half a turn; a harmonic tremolo is the
Bands knob at half a turn; and an amp tremolo is any of those with a medium chosen. Each is
a position, and every one of them passes through plain tremolo on the way.

## Two offsets on one oscillator

There is one `Lfo`, read at up to four offsets:

| | low band | high band |
| --- | --- | --- |
| **left** | `0` | `bands` |
| **right** | `stereo` | `stereo + bands` |

**Stereo** is the offset between the two sides. At zero both duck together, which is a
tremolo; at half a turn they are in opposition, which is an auto-pan.

**Bands** is the offset between the two halves of the spectrum. At zero they move together,
which is a tremolo; at half a turn they are in opposition, which is a harmonic tremolo —
the balance between the halves swings right across while the level barely moves.
`dsp-core/src/effects/README.md`
is the argument for this being a knob rather than a second effect, and the short version is
that the split is complementary, so a band offset of zero is the plain tremolo it was *bit
for bit* rather than one that has been through a filter pair and come back nearly unchanged.

**Split** is where the two halves divide. It is inert while Bands is at zero, because then
there is only one half, and the panel greys it out to say so — the component never runs the
filter at that setting, so the greying is a fact and not a hint.

## The oscillator is the whole oscillator

Shape, Skew, Bias and Jitter all reach the same `Lfo` the delay sweeps use. A tremolo
offering three waveforms where the Modulation panel offers an axis would be the same
control with less of it (ADR-0029).

What the four mean here is amplitude rather than delay, which changes what they sound like
and not what they are:

- **Shape** walks triangle → sine → square. The square end is `tanh`-shaped rather than
  instant, because a true square would click.
- **Skew** is how much of the cycle is spent falling rather than rising. Negative falls
  sharply and recovers slowly, which is what an optical cell does — the lamp dies faster
  than the cell forgets it. Positive is the other way round. The centre is the shape as it
  was, to the last bit.
- **Bias** is which end the gain loiters at: open and dipping, or shut and pulsing. It
  moves the baseline without widening the swing, and that costs something — see below.
- **Jitter** blends drift into the cycle. All the way across there is no oscillator left.

### What bias costs

Bias does not widen the excursion, and the normalisation that keeps that promise divides
the cycle by its own peak. So the far end comes in by whatever the near end was
overshooting by: biased open the cycle still reaches unity but no longer reaches silence,
and biased shut it does the reverse.

Neither is a fault. A tremolo biased open that still went fully silent would be the one
with the bug in it. `--bin trem` carries the figures.

### What the reference line across the scope means

The average gain over the drawn cycles — the level the tremolo costs.

It was first drawn on the belief that Shape, Skew and Bias all move it, and the measurement
said no. Every shape on the axis is odd about its zero crossings and the skew warp is odd
about the same two points, so the oscillator averages zero at any shape and any skew; the
gain law is affine in it, so the mean gain is `1 - depth/2` whatever those two are set to.
**Bias is the one control that is not an odd operation, and it is the one that moves the
line.** The other thing that moves it is Bands: with the halves apart the line is the
average *across* them, and that it holds still while the curves swing is the whole of what
a harmonic tremolo is.

## The amplifier is in series, and there is no loop for it to be in

`dsp-core/src/controls/character/README.md` puts the character blocks *inside* the
feedback path, which is right
where the repeats are the point: each pass takes the medium again. Nothing circulates here,
so "inside" has no meaning. The block is the stage after the oscillator.

The oscillator in front of it rather than behind is the decision worth stating. In front,
the cycle drives the signal into the amplifier and back out, so the loud half of each cycle
is dirtier than the quiet half — which is what a tube tremolo does and what makes Character
something the tremolo *does*. Behind it, the drive would be a static colour with a level
wobbling after it.

What it costs was written down before it was measured, and the measurement moved it. The
reasoning was that a saturator flattens the loud half of the cycle and must therefore
shrink the depth; at full depth it does not, because the trough is silence, a saturator
cannot lift silence off zero, and the ratio of peak to trough is whatever it was. What it
does do is lift the middle of the travel, so a cycle short of full depth arrives shallower
than it was asked for — and of the five media only the valve does it by an amount worth
naming. The table is in `--bin trem`.

The same bin carries the other half of it, which is that **how much any medium does is a
fact about the level reaching it**. Every stage in a `Character` block is normalised to
pass a quiet signal unchanged, so a quiet signal through the transistor amplifier at full
character is within a few thousandths of a wire. That is a clipper with nothing to clip
rather than a flavour that has collapsed, and it is why the distinctness test above sends a
loud signal and says so.

### Every medium, including the one that lost half of itself

All five of the core's flavours are offered. Four of them are whole here; **BBD** is not —
a bucket brigade's clock coupling and its register's wobble both live on a delay line, and
there is no delay line. What is left of it is the drive and the compander.

Whether that is still a sound of its own is a measurement and not an opinion, and
`every_medium_measures_apart_from_the_others_without_a_line` is the one that decides it. If
it ever fails, the honest fix is to stop offering the medium that has collapsed into its
neighbour, not to loosen the bound.

## Mix and Depth are the same control, until they are not

On a linear path they are *exactly* the same control. The blend is `dry(1-m) + dry·g·m`,
which is `dry` times `(1-m) + g·m` — an affine map of the gain, and the gain law is itself
affine in the oscillator, so the composition is the same law at depth `d·m`. Both channels
take the same map, so a stereo offset does not rescue it: an auto-pan blended halfway is a
shallower auto-pan and not a narrower one.

The panel carries both anyway, because the amplifier is what separates them. A saturator
flattens the loud half of the cycle, so the wet path stops being a scaled copy of the dry
and blending it stops being a depth change.
`the_amplifier_is_what_makes_mix_a_control_of_its_own` checks that against the *closest*
depth the blend could possibly be, so it cannot pass merely by the two sitting at different
levels.

## The scope

Two cycles rather than one, which is the difference between a shape and a rhythm. A skewed
cycle drawn once is a curve that happens to lean; drawn twice it is a pulse with a gap after
it, which is what the control is for. The delay's scope draws one cycle, because a sweep is
a shape and nobody taps along to it.

One curve per gain that *differs*. Four reads exist and fewer are distinct: with the sides
together and one band there is one curve, and a second drawn exactly under the first would
say there are two of something when there is one.

The box is fixed at the whole of the gain's range rather than fitted to the trace. A box
that auto-ranged would make every depth fill it equally, which is to say the Depth knob
would change the numbers beside the picture and nothing inside it.

The amplifier is deliberately not in the picture. Character acts on the signal, not on the
gain, so a trace through it would be a drawing of what one envelope-shaped input happens to
come out as rather than of what the four knobs below the box do.

The curve is built from the component's own two halves — `Tremolo::lfo` for the oscillator
and `Tremolo::gain_for` for the law that turns its reading into a gain — rather than from a
formula written out again for drawing. `a_copy_of_the_oscillator_through_the_gain_law_is_what_the_audio_gets`
is the measurement that this is the arithmetic the audio takes.

## Presets

A local table of figures rather than a `dsp_core::Settings`, which is issue #74: a front end
that is a chain over components has no engine for one to resolve against. Every field is a
control on the panel, deliberately — a preset that set something the panel does not show
would be a patch nobody could get back to by hand.

Out Gain is the one control a preset never writes. A preset is a sound, and one that reached
the output level would undo a level set for the track rather than for the patch.

Sync is the other side of that argument and lands the other way: every preset turns it off.
The rate is the patch and not the track, and with Sync on the division decides it while the
knob carrying the preset's figure is not drawn at all — so the patch would be a speed nobody
wrote, under a name that claims one.

The picker shows a name for as long as the patch is still that preset, and the name is read
back through `Preset::still_applies` rather than trusted. Sync is part of that comparison,
so a patch synced after the fact stops claiming the name.

Two tests hold the contract. `every_control_is_either_a_presets_business_or_declared_exempt`
walks `param_map` and asks the code what `apply` touched, so a control added later fails
until someone declares which it is; the exemptions are Out Gain and Trem Div. The greyed
knobs are the other half: a preset on Clean leaves Character at zero, and one with Bands at
zero leaves Split where the knob already stood.

## Still open

- The real Brownface filters are not complementary, and the phase error between them is
  part of what it sounds like. A control on the split itself would reach it;
  `dsp-core/src/effects/README.md` says
  why that is not a reason to have two signal paths now.
- The engine's own tremolo stage has the band offset available and does not offer it.
- Tempo sync. The rate is in hertz and nothing here reads the host's clock (R62).
