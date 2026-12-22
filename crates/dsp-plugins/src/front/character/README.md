# Character

One medium, how hard it is driven, and nothing around it.

The Character block every delay carries in its loop, taken out of the loop and offered on its own: a `dsp_core::Character` block, the one-pole loss its medium asks for, a dry path to blend against, and an output gain. No line, no oscillator, no feedback.

## Signal path

```text
 in L/R ─┬──────────────────────────────────── dry ─────────┐
         │                                                   │ × (1 − Mix)
         └─► Character block ─► medium loss ─── × Mix ──────(+)─► × Out Gain ─► out
             (Mode, Character)  (one pole)
```

- **Nothing is in a loop**, so this is the case `dsp-core/src/controls/character/README.md` calls the output placement: a saturator here shapes the signal once, and a quantiser's grain is flat rather than rising to meet a tail.
- **The block and the loss are stepped over at the clean end**, so Clean, or any mode at zero, is a wire to the last bit and costs nothing.

## The controls

**Mode** is the shared `units::Medium` the Tremolo, the Modulation and the delays offer, Clean included. Clean is no medium rather than a sixth one, and greys Character out because there is nothing for it to drive.

**Character** is the core's amount axis for that medium, fitted per medium and clean at zero for all of them.

**Mix** and **Out Gain** are the output stage every front end has, and **Balance** is the bar every front end has beside them.

## What a bucket brigade is without a line

The core's Analog flavour is a clock-coupled filter, a register wobble, a compander and a drive. The first two need a delay line to be on and are absent here, as on the Tremolo, so BBD is the compander and the drive. `every_mode_measures_apart_from_the_others_without_a_line` is what says it is still a machine of its own.

## Level is part of the setting

Every stage in the block is normalised to pass a quiet signal unchanged and to bite as the level rises, which is what keeps the delays' decay times honest. On its own that means a quiet track passes nearly untouched at any Character: how much a mode does is a fact about the level arriving as much as about the knob.

Not a Send effect. Like the Tremolo, it acts on the signal itself, so the header carries no Output mode.
