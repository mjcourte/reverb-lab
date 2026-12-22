# Dual Delay

Two delay lines, hard left and hard right, with a medium and a sweep over both.

A chain over `StereoDelay`, not a view of `Engine`: there is no network behind the repeats and no tap grid in front of them. The grid is [Multitap Delay](../multitap/README.md), which holds one time and can therefore give each tap its own sweep depth and phase. This plugin keeps one tap, the base read every delay has. `../DEAD-ENDS.md` carries both closures.

## Signal path

```text
 in L/R ─┬──────────────────────────────────────────── dry ────────────────────────────────────┐
         │                                                                                     │ × (1 − Mix)
         └─► Input (Mono sums L+R) ─► line L, line R ─► Character* ─► Wet HP ─► Wet LP ─► Ducking ─►(+)─► × Out Gain ─► out
                                      (below)           (In Loop off)                    ▲       × Mix
                                                                                  key: dry┘
```

Inside the lines, drawn for the left. The right is the same with L and R swapped, so loop L reaches line R at Cross R:

```text
 feed L ─►(+)─► line L ─┬─► read at Time L + Offset L, swept ─────────────────────────────────► wet L
           ▲            └─► read at Time L, swept ─► Diffusion ─► Damping ─► Character* ─► × Feedback ─► loop L
           ├── loop L × (1 − Cross L)
           └── loop R × Cross L
```

`*` Character is in one place or the other: in the loop with In Loop on, so every lap passes through it again, and after the two lines are summed with it off, so every repeat is coloured once and alike.

- **Two reads a line.** The loop reads at Time, so the repeats keep their spacing. The output reads Offset later, so only the first arrival moves.
- **Diffusion, then Damping, then Character, then Feedback**: what the medium smears, what it loses, the electronics after it, and the level going back on. `dsp-core/src/effects/stereo_delay/README.md` has the order and the loop-length correction that keeps Diffusion from moving the repeats.
- **The filters and the ducker are on the wet alone**, after the lines and outside every loop, so they shape what is heard without changing how long the repeats last. The ducker listens to the dry.

## The two lines

| Control | What it is |
| --- | --- |
| Time L / Time R | Where each line reads, from a tenth of a millisecond to two seconds |
| Sync, Div L / Div R | The same two times as note divisions of the host tempo |
| Offset L / Offset R | Moves where that side is heard later by a fraction of its own time, while its loop keeps the time, so the first arrival is late and the repeats keep their spacing. One side offset against the other is how two sides at one time interleave. Shown as a percentage of that side's own time |
| Feedback / Fb R | How much of each line is written back into itself |
| Link Feedback | Holds the right at the gain that makes it decay at the *same rate* as the left, which at a different time is a different number |
| Cross L / Cross R | How much of the other line each one is written from |
| Link Cross-feed | Holds the right cross-feed at the left's, which is the symmetric figure every delay has |
| Damping | How much each lap loses at the top, shared by the two lines |
| Diffusion | How far each lap is smeared on its way round, shared by the two lines |

A row of that box is a line, left above right, and the two controls both lines share sit under them.

One wide logarithmic sweep rather than a range picker. There is no Range control: a skew of −2.5 puts the midpoint of the knob near 40 ms and reaches one to ten milliseconds in the first third of its travel, so a flange and a two-second echo are the same knob.

### Linking the feedback is not copying it

Two lines at different times with the same feedback gain do not decay at the same rate, the shorter one gets more laps in the same second and dies sooner. The link holds the right at `g_L ^ (t_R / t_L)`, which is the gain that makes the two decay envelopes coincide. Setting them both to 0.6 makes the sides drift apart; linking them makes a stereo delay with two times sound like one delay heard from two places.

### The cross-feed is a pair

Both at once is the figure every delay has: the sides stay apart, or they swap. Set separately, one side can keep its own train while the other only echoes it a lap behind. `One Way Cross` is that layout, and `dsp-core/src/effects/stereo_delay/README.md` is why the core had to change for it.

## The medium

The box is the device and how much of it, which is what it is on every front end in the suite that has a medium. **Damping and Diffusion are with the lines**, being what a lap loses and how far it is smeared: a plugin holding more than one line or more than one engine keeps a set per line, and the [Mega](../mega/README.md) is the case that shows why, where `Near and Far` is a bright figure in front of a dark one through one tape machine.

The coupling is still there in the audio, where it belongs: `CharacterSpine` takes the damping cutoff as an argument and scales it, which is how the bucket-brigade device gets brightness that follows its own clock. A knob is drawn beside the thing it belongs to, not beside everything it reaches.

Character at zero reads `Clean`, on every device, because at zero the device chooser decides nothing. There is no sixth "clean" device: that would add a variant to an enum the Lab also stores, moving every saved Device value by one.

**In Loop** places the character blocks inside the feedback path rather than after it, so each lap is worked on again, `dsp-core/src/controls/character/README.md`.

**Diffusion** is the one of the two that is not about dulling. It is a chain of four allpasses in the feedback path, so each lap is smeared again and a clean echo becomes a soft one and then a wash. It is a control of its own rather than part of the Character axis because a diffuser is the geometry of the medium and that axis is a choice of device, a tape machine in a stairwell being two facts (`dsp-core/src/effects/stereo_delay/README.md`).

Two things about it are worth knowing before reaching for it. **The repeats do not move**, because the loop-length correction holds the loop closed where the Time knob says. **And the control stops at a third of the reverb's ceiling**, because a Schroeder section's `-g` precursor has only one line to hide behind here rather than sixteen and a matrix. Both are `dsp-core/src/effects/stereo_delay/README.md`.


## The sweep

Depth in milliseconds, rate in hertz, and five controls over the shape: axis, skew, bias, jitter and stereo phase. The display plots **deviation from each line's own resting time**, one trace a line, rather than absolute milliseconds, which is the only way one picture can describe two lines at different times.

The depth ceiling follows the *shorter* line, at half its time or sixty milliseconds, whichever is less. A sweep deeper than that reaches past the start of the line, and the delay clamps a read it cannot serve rather than failing, so the symptom would be a knob that stopped doing anything with no indication why.

Under the linear mapping a depth in milliseconds is the same number of milliseconds on both lines, so both deviate by the same interval and nothing has to be said per side. Bias is the exception: it is absolute, so it moves the *ratio* between the two times rather than both equally.

## Input

**Mono or Stereo**, and that is the whole of what it says: whether the two incoming channels are summed before the lines see them. The dry path is never summed either way. Width here is the two times and the cross-feed pair, and independence is cross-feed at zero, which `Dual Mono Delay` and `Dual Digital` say in their own figures rather than in a menu (`../DEAD-ENDS.md`).


## Output

Post high-pass and post low-pass on the wet path, a dry/wet mix, and Out Gain. Out Gain is the one control no preset writes: a preset is a sound, and one that reached the output level would undo a level set for the track rather than for the patch.

## What In Loop does when it is off

Both placements run the character blocks; they differ in *where*. With In Loop on, each repeat passes through them again on every lap, so the colouring compounds, a tape echo gets dirtier as it decays, which is what a tape echo does. With it off the blocks sit on the delay's output instead, after every tap has been summed, so the whole wet signal is coloured once and every repeat is coloured identically.

One consequence is not cosmetic. A nonlinearity *inside* the loop cuts the loop gain as the level rises, so the loop finds a level and sits there, which is why feedback is allowed past unity only when In Loop is on and the chosen device bounds a loop. Off, the ceiling stays below unity, and a feedback setting above it is held down whatever the knob says.

## Why the preset list is short

Six presets, and all six differ across the two lines. That is not curation for its own sake: the plugin writes **both** lines from the same signal unless the source is genuinely stereo, so two lines at one time, one feedback and a cross-feed pair summing to unity hold the same samples for ever (`dsp-core/src/effects/stereo_delay/README.md`). The output is dead centre and nothing the cross-feed does can part them. Six one-line sounds left the list for that reason, Ping Pong among them; it is now a tap layout on the [Multitap Delay](../multitap/README.md), where the line is the round trip and the two sides are two reads of it.

Two guards. `every_preset_actually_uses_both_lines` compares the four pairs a preset can differ in, the times and the offsets and the feedbacks and the cross-feeds. `every_preset_measures_different_on_the_two_sides` renders each preset from a mono source and is the one that decides, the parameter check staying because it names which pair to reach for. `../DEAD-ENDS.md` is why it takes two.

Closed ideas, and the measurements that closed them, are in `../DEAD-ENDS.md`.
