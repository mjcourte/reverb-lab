# Modulation

Chorus, vibrato and flange over one swept delay.

`crates/dsp-plugins/src/front/modulation/`, exported as `BitShopModulation`.

## Signal path

```text
 in L/R ─┬────────────────────────────────────────────── × Dry, at Bal ─────────────────────────────────┐
         │                                                                                              ▼
         └─►(+)─► line ─┬─► V1…V4, each read swept at its Depth and Phase ─► × Level ─► Pan ─► Σ ─► Character ─► medium loss ─► Wet HP/LP ─►(+)─► × Out Gain ─► out
             ▲          │
             │          └─► loop read, swept at the deepest heard voice's depth ─► Damping ─┐
             └──────────────────────────────── × Feedback ◄─────────────────────────────────┘
```

- **No Mix.** The dry is one more source with a level and a place, added to the voices, rather than the other end of a crossfade.
- **The medium is after the voices**, once, because a chorus at zero feedback sends nothing round a loop for an in-loop block to act on. The loss stays in the loop as well, so a flange's repeats still darken lap by lap.
- **The loop reads once**, so it sweeps at the deepest voice that is heard, and no voice reaches somewhere the loop never went.

## One structure

Those three effects *are* one structure: a delay a few milliseconds long, swept, heard against the dry. Vibrato is that with the dry turned off, chorus is it with both up, and flange is it with the sweep short and the loop fed back. Nothing switches between them, the knobs walk from one to the next, which is ADR-0029's preferred shape for a control and the same argument ADR-0028 makes one tier down.

## There is no Mix knob, and that is the point

Mix is a crossfade, and a crossfade cannot say "wet left, dry right" or "three voices, the quietest in the middle". The dry is a channel with a level and a place; the four voices are channels with a level and a place; the balance is whatever those add up to. A voice at zero is a voice that is off, so there is no count to keep in step with the levels either, and the panel opens with two up and two down rather than carrying a Voices selector that would say the same thing in a second place.

The dry's placement is a **balance** and the voices' is a **pan**. The dry may be a stereo source, and summing it in order to place it would throw away the image the voices are there to widen; each voice sums its input because a voice is one read of one delay line and has nowhere else to come from.

## A voice is a tap, and it carries four things

Level and pan put it somewhere; depth and phase decide how it moves.

The phases are what make three voices a tri-chorus rather than one loud one, and the depths are what the units these come from actually varied between voices: a per-tap sweep models several machines fed from one input rather than several pickups on one machine (`dsp-core/src/primitives/multitap/README.md`). Equal levels at unequal depths is the arrangement, and a mixer per voice is not what those units had.

Silent voices keep their place in the array. Closing the gap would move voice three into voice two's slot and hand it voice two's phase.

## Depth belongs to the voice, not to the panel

There is no global depth. Each voice's knob is a share of Delay Time directly, so the reading means something on its own, and a sweep deeper than the time it is centred on, which would ask for a read position that does not exist, is not expressible.

What goes round the feedback loop sweeps at the **deepest heard voice's** depth. The loop has one read and has to pick one, and the deepest is the only choice that never has a voice reaching somewhere the loop never went. Each voice's share is then taken against that, so every voice still lands where its own knob says. With every voice still, the base depth is zero and the delay does not move.

A silent voice reaches nowhere, so its depth is left out of that choice. That is what lets the panel grey out a silent voice's Pan, Depth and Phase, as the Multitap greys a silent tap's: counting it would leave a greyed Depth that still moved the loop. The level knobs always turn, being how a voice is brought in, and the dry's Bal goes grey with the dry.

## A flavour decides the mapping as well as the blocks

BBD means a bucket brigade, and a bucket brigade has no read pointer to move: it has a clock, and modulating the clock lands on the delay time as its reciprocal, so the sweep reaches further out than it reaches in. That is part of what a BBD is rather than a separate preference, so it is not a separate control. The flavour rule applied to a mapping: the flavour decides what the amount drives.

Clean is the fourth button and the absence of a medium rather than a medium of its own. The Lab and the Delay reach a clean sound by winding Character to zero, which on a panel where the flavour is four buttons in a row would be a state with no button.

## The medium is `Post` here

`StereoDelay` puts the character blocks and the damping filter on the feedback path, which is right where the repeats are the point. A chorus has no repeats: it runs at zero feedback, so an in-loop block processes nothing at all (`../DEAD-ENDS.md`). This front end places them `Post`, on the summed voices, and applies the medium's loss to the wet output as well as to the loop. A voice is a read off the delay line and the line is the medium, so what you hear has been through it once, and that is the one pass the output filter is. It stays on the loop too, which is what still makes each repeat darker than the one before.

Two consequences. The blocks sit after the voices are summed and panned, so all four share one pair. And the feedback ceiling drops from 1.5 to 0.995, because in-loop drive is what bounds a loop past unity; this panel's Feedback stops at 0.95, so nothing is clamped that was not clamped before.

Clean is no medium at all, so Character has nothing to drive and the panel greys it out, which `character_moves_a_medium_and_does_nothing_at_all_on_clean` measures rather than assumes.

## The filters are on the wet alone

After the voices and before the dry is added, so what is being shaped is the effect rather than the mix, and the dry arrives as it left. That is the opposite of where the Lab puts its post pair, deliberately: the Lab's is a master tone control and this one is part of the medium. Both reach a value at which they are off, which is why neither needs a switch beside it, and both are stepped over outright at that value rather than left running flat.

## The scope

The picture is built from `Lfo` and `swept_position`, the same two pieces `StereoDelay` uses, rather than from a formula written out again for drawing. A picture drawn from its own idea of the waveform is a second implementation of it, and the first time the two disagree the picture is the one that convinces. `sweep::SweepSetting` is the single derivation both the audio path and the drawing read.

The window is centred on the resting time with a floor of half that either side. Without the floor the box would auto-range, and then every depth would fill it equally: a depth knob that changed the numbers beside the picture and nothing in the picture itself. Past the floor the box follows, because a curve growing past its frame would read as clipping.

Jitter is drawn from a fresh oscillator each frame at a fixed seed, so it is a stable picture of what jitter does rather than a live trace of what it is doing right now.

## Presets

The core's Chorus, Flange and Dimension presets are `Settings` for `Engine`, and ADR-0053 says presets are re-cut per front end rather than re-tagged. A chain over components has no engine for those to resolve against, so `presets::PRESETS` is a local table, which is what re-cutting turned out to mean for a chain (`../README.md`).

Eight, arranged from least movement to most rather than alphabetically, so the list reads as a walk along the one axis these effects share: width, then depth, then the comb.

| Preset | What it is |
| --- | --- |
| Chorus | Two voices half a cycle apart, shallow and slow |
| Dimension | Two in opposition, barely moving: width with no audible wobble |
| Ensemble | A bucket brigade swept in clock space: thick, dark, leaning long |
| Tri-Stereo | Three a third of a cycle apart at falling depths, equal levels |
| Symphonic | Four, slow and wide, jittered so they never quite line up |
| Vibrato | The dry off, so there is nothing left to beat against |
| Flange | A sweep short enough that the comb is the sound, fed back |
| Jet Flange | Feedback near the limit, skewed so the climb is slower than the fall |

Out Gain is deliberately left alone by every preset. A preset is a sound, and one that reached the output level would undo a level set for the track rather than for the patch.

Sync goes the other way and every preset turns it off. A chorus and a flange are told apart by their speed, so a rate stated in hertz is the patch; with Sync on the division decides it and the knob carrying the preset's figure is not drawn at all. `still_applies` reads Sync too, so a patch synced after the fact stops claiming the name.

Five tests hold the table: every value inside its own control's range (a figure outside it is not an error, it is a silent clamp), no two drawing the same sweep, no two sharing a name, every control either written by a preset or declared exempt (`param_map` walked and the code asked what `apply` touched, with Out Gain and Sweep Div the exemptions), and nothing on Clean leaving Character turned up behind a greyed knob.

Only that last direction, though. A flavour carries a `mapping` as well as a `spine`, so Chorus takes Dig for how it scales the sweep and wants none of its grit; the tremolo, where a medium is the amplifier and nothing else, can fairly require the converse and this cannot.

Closed ideas, and the measurements that closed them, are in `../DEAD-ENDS.md`.

