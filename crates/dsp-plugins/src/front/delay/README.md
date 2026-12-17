# Dual Delay

Two delay lines, hard left and hard right, with a medium and a sweep over both.

## It is a chain now, and it used to be a network

This front end was a view of `Engine`: it composed parameter groups, resolved through the
shared engine, and held five groups it never showed — the network's interior, the tremolo,
the feed matrix, the gate and the detuner — at their defaults for the life of the instance.
Forty parameters, carried so that one preset could play.

That preset was `Circulating Delay`, which ran entirely on the FDN with the stereo delay
silent. It has since left the core's list, which is the FDN's reverb sounds, and the figure
is a tap layout on the [Multitap Delay](../multitap/README.md)
(`dsp-core/src/instrument/README.md`).

Issue #25 then measured the layout it was imitating and found the premise was wrong:
the PCM70's three arrivals are reachable on one line, because the loop is the *whole cluster*
rather than its first step. Put the base read at the end of the pattern and the earlier
arrivals at negative spacings — shorter reads on the same line — and the figure comes round
every lap instead of averaging into a wash.

So the network left, and with it the Continuum and Tail columns. `../README.md` is the
record.

## And the tap grid left too

For a while this panel held two independent times *and* a four-tap grid, because
`StereoDelay` supports both: the taps are extra reads on each line. What it does not support
is both being *useful* at once. A tap's read position is per channel and its image is not, so
with Time L ≠ Time R every tap is heard twice, at one point in the image, at two different
times. That is a smear rather than a layout.

The grid is now [Multitap Delay](../multitap/README.md), which holds one time and can therefore give
each tap its own sweep depth and phase. `../README.md` is the record. This plugin keeps
one tap,
which is the base read every delay has.

## The two lines

| Control | What it is |
| --- | --- |
| Time L / Time R | Where each line reads, from a tenth of a millisecond to two seconds |
| Sync, Div L / Div R | The same two times as note divisions of the host tempo |
| Offset L / Offset R | A second read a fraction of the time past the first, so each lap arrives twice. Shown as a percentage of that side's own time |
| Feedback / Fb R | How much of each line is written back into itself |
| Link Feedback | Holds the right at the gain that makes it decay at the *same rate* as the left, which at a different time is a different number |
| Cross L / Cross R | How much of the other line each one is written from |
| Link Cross-feed | Holds the right cross-feed at the left's, which is the symmetric figure every delay has |

One wide logarithmic sweep rather than a range picker. There is no Range control: a skew of
−2.5 puts the midpoint of the knob near 40 ms and reaches one to ten milliseconds in the
first third of its travel, so a flange and a two-second echo are the same knob.

### Linking the feedback is not copying it

Two lines at different times with the same feedback gain do not decay at the same rate — the
shorter one gets more laps in the same second and dies sooner. The link holds the right at
`g_L ^ (t_R / t_L)`, which is the gain that makes the two decay envelopes coincide. Setting
them both to 0.6 makes the sides drift apart; linking them makes a stereo delay with two
times sound like one delay heard from two places.

### The cross-feed is a pair

Both at once is the figure every delay has: the sides stay apart, or they swap. Set
separately, one side can keep its own train while the other only echoes it a lap behind.
`One Way Cross` is that layout, and `dsp-core/src/effects/stereo_delay/README.md` is why the core had
to change for it.

## The medium

Damping and Character sit together, because they are the two halves of one question — what
dulls a repeat. Damping is the loss coming off the medium, a lowpass inside the loop;
Character is the electronics after it, and `CharacterSpine` already takes the damping cutoff
as an argument and scales it, which is how the bucket-brigade device gets brightness that
follows its own clock.

Character at zero reads `Clean`, on every device, because at zero the device chooser decides
nothing. There is no sixth "clean" device: that would add a variant to an enum the Lab also
stores, moving every saved Device value by one.

**In Loop** places the character blocks inside the feedback path rather than after it, so
each lap is worked on again — `dsp-core/src/controls/character/README.md`.

**Diffusion** is the third knob in that box and the one that is not about dulling. It is a
chain of four allpasses in the feedback path, so each lap is smeared again and a clean echo
becomes a soft one and then a wash. It is beside Character rather than inside it because a
diffuser is the geometry of the medium and the Character axis is a choice of device — a tape
machine in a stairwell is two facts (`dsp-core/src/effects/stereo_delay/README.md`).

Two things about it are worth knowing before reaching for it. **The repeats do not move.**
Four allpasses lengthen the loop by their summed lengths, which would walk a dotted eighth
off the beat; the delay reads its feedback tap that much early so the loop closes where the
Time knob says, and the taps, which are read from the line and not from the loop, never
notice. **And the control stops well short of the reverb's.** A Schroeder section passes a
little of its input with no delay at all, so a chain of four passes that copy a chain-length
ahead of the repeat as a pre-echo; the network buries it under sixteen lines and a matrix
and a single delay line has nothing to bury it behind. The ceiling is a third of the
network's, which is where density stops being bought and the precursor starts being heard.


## The sweep

Depth in milliseconds, rate in hertz, and five controls over the shape: axis, skew, bias,
jitter and stereo phase. The display plots **deviation from each line's own resting time**,
one trace a line, rather than absolute milliseconds — which is the only way one picture can
describe two lines at different times.

The depth ceiling follows the *shorter* line, at half its time or sixty milliseconds,
whichever is less. A sweep deeper than that reaches past the start of the line, and the delay
clamps a read it cannot serve rather than failing, so the symptom would be a knob that
stopped doing anything with no indication why.

Under the linear mapping a depth in milliseconds is the same number of milliseconds on both
lines, so both deviate by the same interval and nothing has to be said per side. Bias is the
exception: it is absolute, so it moves the *ratio* between the two times rather than both
equally.

## Input

**Mono or Stereo**, and that is the whole of what it says: whether the two incoming
channels are summed before the lines see them. The dry path is never summed either way.

It used to be a four-way menu that also decided the output's width and forced the
cross-feed to zero, which made it a second place to set controls this panel already
carries. Width here is the two times and the cross-feed pair; independence is cross-feed at
zero, which is what `Dual Mono Delay` and `Dual Digital` now say in their own figures
(`../README.md`).


## Output

Post high-pass and post low-pass on the wet path, a dry/wet mix, and Out Gain. Out Gain is
the one control no preset writes: a preset is a sound, and one that reached the output level
would undo a level set for the track rather than for the patch.

## What In Loop does when it is off

Both placements run the character blocks; they differ in *where*. With In Loop on, each
repeat passes through them again on every lap, so the colouring compounds — a tape echo gets
dirtier as it decays, which is what a tape echo does. With it off the blocks sit on the
delay's output instead, after every tap has been summed, so the whole wet signal is coloured
once and every repeat is coloured identically.

One consequence is not cosmetic. A nonlinearity *inside* the loop cuts the loop gain as the
level rises, so the loop finds a level and sits there — which is why feedback is allowed past
unity only when In Loop is on and the chosen device bounds a loop. Off, the ceiling stays
below unity, and a feedback setting above it is held down whatever the knob says.

## Why the preset list is short

Five presets, and all five differ across the two lines. That is not curation for its own
sake: the plugin writes **both** lines from the same signal unless the source is genuinely
stereo, so two lines at the same time, the same feedback and the same cross-feed hold the
same samples for ever. The output is dead centre and nothing the cross-feed does can part
them.

`Ping Pong` shipped that way and measured L == R on every arrival — a centred mono delay
wearing a stereo name. It is now a tap layout on the
[Multitap Delay](../multitap/README.md), where the
line is the round trip and the two sides are two reads of it, so arrivals alternate whatever
the input is. Five more one-line sounds went with it: Slapback, Lo-Fi Digital, Tape Echo,
Bucket Brigade and Dotted 8th.

`every_preset_actually_uses_both_lines` is the guard. A preset is dual if any of its four
pairs differ — the times, the offsets, the feedbacks, or the cross-feeds — and that is the
whole list of ways two lines can be told apart.

### The rule is about writes, not settings

`every_preset_actually_uses_both_lines` compares parameters, and parameters are not what is
heard. With `direct = 1 - crossfeed` the two lines are written as

```text
  L = in + f_L (1 - c_l) + f_R c_l
  R = in + f_R (1 - c_r) + f_L c_r
```

so their coefficient vectors agree whenever **`c_l + c_r == 1`**, and at equal times and
equal feedback the lines then hold the same samples for ever. `One Way Cross` sat at 0 and
1 — the extreme of that condition rather than an escape from it — and shipped mono on a
dual panel, found by ear from a test bundle. Its right line now reads at 540 ms against the
left's 360, which is the only thing that can part two lines holding one sequence.

`every_preset_measures_different_on_the_two_sides` renders every preset from a mono source
and is what decides now; the parameter check stays because it names which pair to reach for
(`../README.md`).
