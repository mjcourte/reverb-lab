# Tremolo

An oscillator on the gain, and the amplifier it drives.

The smallest chain in the suite and the one with the most oscillator: a `dsp_core::Tremolo`, a `dsp_core::Character` block behind it, a dry path to blend against, and an output gain. No FDN, no delay line, no feed matrix, and no parameters for any of them (ADR-0053).

Four named effects come out of it and none of them is a mode. Plain tremolo is the middle of the panel; an auto-pan is the Stereo knob at half a turn; a harmonic tremolo is the Bands knob at half a turn; and an amp tremolo is any of those with a medium chosen. Each is a position, and every one of them passes through plain tremolo on the way.

## Signal path

```text
 in L/R ─┬─────────────────────────────────────────────────── dry ───────────────────────────┐
         │                                                                                    │ × (1 − Mix)
         └─► split at Split ─┬─ low  × g(t)          ─┐                                       │
             (Bands > 0 only)└─ high × g(t + Bands)  ─┴─(+)─► Character ─► medium loss ──────►(+)─► × Out Gain ─► out
                                                                                     × Mix
 g(t): one oscillator through the gain law, Rate, Depth, Shape, Skew, Bias, Jitter
       the right side reads it at t + Stereo
```

- **Four reads of one oscillator**: two sides at Stereo apart, and two bands at Bands apart. At zero Bands there is one band and the split is not run at all.
- **The amplifier is after the oscillator**, so the loud half of each cycle is driven harder than the quiet half, which is what makes Character part of the tremolo rather than a colour behind it.

## Two offsets on one oscillator

There is one `Lfo`, read at up to four offsets:

| | low band | high band |
| --- | --- | --- |
| **left** | `0` | `bands` |
| **right** | `stereo` | `stereo + bands` |

**Stereo** is the offset between the two sides. At zero both duck together, which is a tremolo; at half a turn they are in opposition, which is an auto-pan.

**Bands** is the offset between the two halves of the spectrum. At zero they move together, which is a tremolo; at half a turn they are in opposition, which is a harmonic tremolo: the balance between the halves swings right across while the level barely moves. `dsp-core/src/effects/README.md` is the argument for this being a knob rather than a second effect.

**Split** is where the two halves divide. It is inert while Bands is at zero, because then there is only one half, and the panel greys it out to say so. The component never runs the filter at that setting, so the greying is a fact and not a hint.

## The oscillator is the whole oscillator

Shape, Skew, Bias and Jitter all reach the same `Lfo` the delay sweeps use. A tremolo offering three waveforms where the Modulation panel offers an axis would be the same control with less of it (ADR-0029).

What the four mean here is amplitude rather than delay, which changes what they sound like and not what they are:

- **Shape** walks triangle → sine → square. The square end is `tanh`-shaped rather than instant, because a true square would click.
- **Skew** is how much of the cycle is spent falling rather than rising. Negative falls sharply and recovers slowly, which is what an optical cell does: the lamp dies faster than the cell forgets it. Positive is the other way round. The centre is the shape as it was, to the last bit.
- **Bias** is which end the gain loiters at: open and dipping, or shut and pulsing. It moves the baseline without widening the swing, and that costs something.
- **Jitter** blends drift into the cycle. All the way across there is no oscillator left.

### What bias costs

Bias does not widen the excursion, and the normalisation that keeps that promise divides the cycle by its own peak. So the far end comes in by whatever the near end was overshooting by: biased open the cycle still reaches unity but no longer reaches silence, and biased shut it does the reverse.

Neither is a fault. A tremolo biased open that still went fully silent would be the one with the bug in it. `--bin trem` carries the figures.

### What the reference line across the scope means

The average gain over the drawn cycles, which is the level the tremolo costs: `1 - depth/2`, moved only by Bias and by Bands. `../DEAD-ENDS.md` is why those two and not Shape or Skew.

## The amplifier is in series, and there is no loop for it to be in

`dsp-core/src/controls/character/README.md` puts the character blocks *inside* the feedback path, which is right where the repeats are the point. Nothing circulates here, so "inside" has no meaning: the block is the stage after the oscillator.

The oscillator in front of it rather than behind is the decision worth stating. In front, the cycle drives the signal into the amplifier and back out, so the loud half of each cycle is dirtier than the quiet half, which is what a tube tremolo does and what makes Character something the tremolo *does*. Behind it, the drive would be a static colour with a level wobbling after it.

What that costs the depth is a short table in `--bin trem`, and it is not what the obvious reasoning predicted: `../DEAD-ENDS.md`.

### Every medium, including the one that lost half of itself

All five of the core's flavours are offered. Four of them are whole here; **BBD** is not, because a bucket brigade's clock coupling and its register's wobble both live on a delay line and there is no delay line. What is left of it is the drive and the compander.

Whether that is still a sound of its own is a measurement and not an opinion, and `every_medium_measures_apart_from_the_others_without_a_line` is the one that decides it. If it ever fails, the honest fix is to stop offering the medium that has collapsed into its neighbour, not to loosen the bound.

## Mix and Depth are the same control, until they are not

On a linear path they are *exactly* the same control. The blend is `dry(1-m) + dry·g·m`, which is `dry` times `(1-m) + g·m`, an affine map of the gain; the gain law is itself affine in the oscillator, so the composition is the same law at depth `d·m`. Both channels take the same map, so a stereo offset does not rescue it: an auto-pan blended halfway is a shallower auto-pan and not a narrower one.

The panel carries both anyway, because the amplifier is what separates them. A saturator flattens the loud half of the cycle, so the wet path stops being a scaled copy of the dry and blending it stops being a depth change. `the_amplifier_is_what_makes_mix_a_control_of_its_own` checks that against the *closest* depth the blend could possibly be, so it cannot pass merely by the two sitting at different levels.

## The scope

Two cycles rather than one, which is the difference between a shape and a rhythm. A skewed cycle drawn once is a curve that happens to lean; drawn twice it is a pulse with a gap after it, which is what the control is for. The delay's scope draws one cycle, because a sweep is a shape and nobody taps along to it.

One curve per gain that *differs*. Four reads exist and fewer are distinct: with the sides together and one band there is one curve, and a second drawn exactly under the first would say there are two of something when there is one.

The box is fixed at the whole of the gain's range rather than fitted to the trace. A box that auto-ranged would make every depth fill it equally, which is to say the Depth knob would change the numbers beside the picture and nothing inside it.

The amplifier is deliberately not in the picture. Character acts on the signal, not on the gain, so a trace through it would be a drawing of what one envelope-shaped input happens to come out as rather than of what the four knobs below the box do.

The curve is built from the component's own two halves, `Tremolo::lfo` for the oscillator and `Tremolo::gain_for` for the law that turns its reading into a gain, rather than from a formula written out again for drawing. `a_copy_of_the_oscillator_through_the_gain_law_is_what_the_audio_gets` is the measurement that this is the arithmetic the audio takes.

## Presets

A local table of figures rather than a `dsp_core::Settings`, which is R91: a front end that is a chain over components has no engine for one to resolve against. Every field is a control on the panel, deliberately, since a preset that set something the panel does not show would be a patch nobody could get back to by hand.

Out Gain is the one control a preset never writes. A preset is a sound, and one that reached the output level would undo a level set for the track rather than for the patch.

Sync is the other side of that argument and lands the other way: every preset turns it off. The rate is the patch and not the track, and with Sync on the division decides it while the knob carrying the preset's figure is not drawn at all, so the patch would be a speed nobody wrote under a name that claims one.

The picker shows a name for as long as the patch is still that preset, and the name is read back through `Preset::still_applies` rather than trusted. Sync is part of that comparison, so a patch synced after the fact stops claiming the name.

Two tests hold the contract. `every_control_is_either_a_presets_business_or_declared_exempt` walks `param_map` and asks the code what `apply` touched, so a control added later fails until someone declares which it is; the exemptions are Out Gain and Trem Div. The greyed knobs are the other half: a preset on Clean leaves Character at zero, and one with Bands at zero leaves Split where the knob already stood.

Closed ideas, and the measurements that closed them, are in `../DEAD-ENDS.md`.
