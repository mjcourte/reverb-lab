# Mono Delay

One line, read once. The delay anybody reaches for before they want anything in
particular, and the one the other two are specialisations of.

## Why it is its own plugin

The [Multitap](../multitap/README.md) can already say everything here, and did: every preset below
was a Multitap preset, each of them sitting at one tap with Spread at zero. That works, and
it is the wrong panel for it. A grid held at its degenerate case is a panel talking itself
down — six rows of controls that must all be left alone for the patch to be what it is, and
a Count knob whose only correct value is one.

So this is the ordinary case with nothing to hold still. Twenty-two parameters against the
Multitap's fifty, and none of them is a control that has to stay where it is.

## What is not here, and why

**Cross-feed.** Not omitted to keep the panel small — omitted because it could not be
heard. The feedback write is

    line0 <- (1 - c) * f0 + c * f1
    line1 <- c * f0 + (1 - c) * f1

so a symmetric cross-feed *rotates* the pair and leaves the sum `f0 + f1` exactly where it
was. With one time and one read the two lines already hold the same samples, so there is
nothing for the rotation to act on: cross-feed at 0 and at 1 measure identical, to
0.000000.

This is not special to one read. A tap at full Spread places itself by panning what it
reads, and what it reads is that same sum, so a symmetric cross-feed is invisible through
any spread tap — which is why it is live on the Multitap only while Spread is at zero, and
why the [Dual Delay](../delay/README.md)'s cross-feed is *per side*. An asymmetric pair changes the
sum to `(1 - c0 + c1) * f0 + (1 - c1 + c0) * f1` and survives any amount of spread.
`a_symmetric_crossfeed_is_invisible_through_a_spread_tap` holds the measurement.

**Mod Stereo.** That control offsets one line's sweep against the other's. There is one
line.

**A second time.** That is the [Dual Delay](../delay/README.md), and
`every_preset_actually_uses_both_lines` is what keeps the two apart: a preset that sets
both its lines alike is a mono delay on a dual panel, which six of them turned out to be.

## The panel

| Section | What it decides |
| --- | --- |
| Line | Time, free or locked to the host; Offset; Feedback |
| Medium | Which machine the repeats are pretending to be, how much, and how dark |
| Modulation | The sweep on the line, and the four controls that shape its curve |
| Ducking | How far the repeats step aside while the part is playing |
| Output | The wet-only filters, the blend and the level |

Damping sits in Medium beside Character rather than in Line, because `CharacterSpine`
already takes the one as an argument to the other: they are two halves of one question.

**Diffusion** is beside them and is the one control in the box that does not dull anything:
four allpasses in the feedback path smear each lap again, so a clean echo goes soft and then
washes out. The repeats stay where Time put them whatever it is set to —
`dsp-core/src/effects/stereo_delay/README.md` is the
correction that makes that true, and the reason the ceiling here is a third of the reverb's.


The filters are **wet only** — the dry path never reaches them, which is what the Wet
prefix is for.

## Presets

Seven, all of them one line read once:

| Name | What it is |
| --- | --- |
| Slapback | One reflection, no loop at all |
| Quarter Note | Locked to the host, straight, dark enough to sit under a part |
| Dotted 8th | Locked at a dotted eighth |
| Tape Echo | Darker repeats with a transport's wobble |
| Bucket Brigade | An analog register, brightness following the time |
| Lo-Fi Digital | Eight bits inside the loop, so the grain accumulates |
| Ducked Eighth | A long feedback that steps aside for the part |

Out Gain is the one control no preset writes: a preset is a sound, and the output level
belongs to the track.
