# Mega Delay

Two tap engines in parallel, each with its own time and its own four-tap grid.

## Signal path

```text
 in L/R ─┬──────────────────────────────────────────────────────────── dry ─────────────────────┐
         │                                                                                      │ × (1 − Mix)
         └─► Input ─┬─► Engine A ─► × Level A ─┐                                                │
                    │     ▲ │                  ├─(+)─► Wet HP/LP ─► Ducking ─►(+)─► × Out Gain ─► out
                    │     │ │ Send B           │                    key: dry  × Mix
                    │     │ ▼                  │
                    └─► Engine B ─► × Level B ─┘
                     Send A into A's loop
```

Each engine is the Multitap's line and grid, drawn on [Multitap Delay](../multitap/README.md), with one Medium and one sweep shared between the two.

- **Parallel, not a chain.** Both engines read the same feed and neither hears the other's output, so B is a figure against A and not a treatment of it.
- **The engines meet only in their loops.** A tap's Send A and Send B are its shares of A's and B's feedback buses, weighed in one sum, so what crosses is taken from what stays and the pair cannot run away. What crosses arrives a block late, joining the other engine's feedback rather than its input.

## Why two engines and not one bigger one

One engine holding two different times makes every tap arrive twice from one place, because a tap's read position is per channel and its image is not (`dsp-core/src/effects/stereo_delay/README.md`). Growing that engine to eight taps gives more positions that are not positions.

What that leaves unreachable is a real sound: a figure at one time *against* a figure at another. The [Dual Delay](../delay/README.md) has the two times and nothing to place inside them, and the [Multitap](../multitap/README.md) places four arrivals but only within one lap.

Two engines reach it without reopening anything. Each holds **one** time across both its lines, so each grid is unambiguous in exactly the way the Multitap's is. The pair is the new thing, not the engine. `../README.md` carries the part where this is a duplicated path and the project treats those as a last resort.

Nothing here is a copy of the Multitap's code. `TapEngine` is the shared parameter group, `tap_engine_setting` its resolve and `engine_box` / `engine_mod` / `engine_medium` its panel, all below `front/` in `params/taps.rs` and `editor/taps.rs`, nested or called twice. The Multitap nests the group without an id prefix, so its controls keep the ids they shipped with.

Both engines read the same feed and neither hears the other. `../DEAD-ENDS.md` is why they are parallel and not a chain, and why the second grid is not behind a tab.

## The panel

Two engine boxes, stacked, with everything the pair shares beside them. Each box is two rows of seven cells: what the engine has one of over what each of its taps has its own of, aligned in columns, so how loud the engine is sits over how loud each tap is.

| Section | What it decides |
| --- | --- |
| Ducking | How far the whole wet path steps aside while the part plays |
| Output | The wet-only filters, the blend and the level |
| Medium | The device both engines run through, and how much of it |
| Modulation | The sweep over both lines, and the picture of it |
| Engine A / B | Each one's line, its four taps, and how much of it reaches the output |

**One medium and one sweep, two lines and two grids.** The engines are split over tap *times* and only over those, so damping and diffusion stay per engine and sit in that engine's own box, which is where `Near and Far` gets its bright figure in front of a dark one. `../DEAD-ENDS.md` is the rest of that argument.

**How much of each engine comes out is in that engine's own box**, beside the time and the feedback it belongs with, rather than in a Balance box of its own at the top of the panel. A box of two knobs standing beside the Ducking and the Output was mostly air, and the name collided with the balance bar the Output box draws, which measures the level the plugin is adding and is not a control at all.

## Presets

Four, and each one needs both engines:

| Name | What it is |
| --- | --- |
| Three Against Four | A triplet figure against a straight one, both locked to the host |
| Near and Far | A short bright figure in front of a long dark one, at twice the time |
| Trading Fours | Each engine's off-beat taps sent into the other's loop, so the two patterns swap material every lap |
| Two Circles | Circular Delays twice over, at two lap lengths, each diffused |

A preset that silenced an engine, or set the two alike, would be a Multitap patch on a panel twice the size. `every_preset_needs_both_engines` keeps one out of the list.

Those patches are on the menu all the same, after these and under the name of their home: the Multitap's, then the Mono Delay's, which reach here through what the Multitap offers. Each plays on engine A with B out of circuit, its level at zero and nothing crossing either way, and `every_multitap_preset_plays_the_same_in_the_mega` and `every_mono_preset_plays_the_same_in_the_mega` hold them to their homes to the bit (ADR-0077). They are offered rather than owned, so the rule above still says what a Mega preset is.

`Two Circles` diffuses its two engines by different amounts, more on the long lap than the short one, so the far cluster keeps the softer edge and stays the far one rather than merely the quieter one. The control itself is the Multitap's, since the engine is.

## The taps trade

Each tap carries **two** sends, named for where they land: on Engine A they read Send A and Send B, on Engine B the other way round. Send A is the tap's share of its own engine's feedback bus, the Multitap's single Send, and Send B is its share of the *other* engine's.

They are one budget, not two gains. The pair is weighed in the same normalising sum as the base read, so raising the far one takes from the near one, and the two engines are a two-line matrix whose column sums are still Feedback. Nothing the eight knobs can be set to runs away; `--bin taproute` sweeps feedback to 1.5 and finds no setting that does (`dsp-core/src/primitives/multitap/README.md`), and `../DEAD-ENDS.md` has the routing this replaced.

What it buys is each engine's pattern turning up in the other's train. It does **not** thicken the tail: routing a tap away simplifies its own engine's loop, so measured echo density goes *down* as the cross goes up. `Trading Fours` is the preset that shows it.

The general case, tap `j` of line `i` feeding every line, is the network's input matrix and belongs with the reverb. Two lines is where one extra knob per tap still says what it does.

## Why the shared boxes are a column and not a row

Medium and Modulation belong to the plugin rather than to either engine, so they are drawn once, in a column beside the engines rather than in a row above them. Two engine boxes stacked come to more height than those two do, so beside them they cost the panel nothing and above it they cost their own: **879 points tall that way against 1227 the other**, and the wide shape is the one that fits a screen.

Closed ideas, and the measurements that closed them, are in `../DEAD-ENDS.md`.
