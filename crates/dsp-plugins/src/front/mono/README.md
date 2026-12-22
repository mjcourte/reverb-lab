# Mono Delay

One line, read once. The delay anybody reaches for before they want anything in particular, and the one the other two are specialisations of.

## Signal path

```text
 in L/R ─┬─────────────────────────────────────────────── dry ─────────────────────────────────────────┐
         │                                                                                             │ × (1 − Mix)
         └─► Input (Mono sums L+R) ─►(+)─► line ─┬─► read at Time + Offset, swept ─► Character* ─► Wet HP ─► Wet LP ─► Ducking ─►(+)─► × Out Gain ─► out
                                      ▲          │                                                         key: dry  × Mix
                                      │          └─► read at Time, swept ─► Diffusion ─► Damping ─► Character* ─┐
                                      └──────────────────────────────── × Feedback ◄────────────────────────────┘
```

The Dual Delay's line with one time and no cross-feed, and a pair of lines run alike so a stereo source keeps its two sides. `*` Character is in the loop with In Loop on and on the output with it off; [Dual Delay](../delay/README.md) has the loop's order and why.

## Why it is its own plugin

The [Multitap](../multitap/README.md) can already say everything here, and did: every preset below was a Multitap preset, each of them sitting at one tap with Spread at zero. That works, and it is the wrong panel for it. A grid held at its degenerate case is a panel talking itself down: six controls a tap that must all be left alone for the patch to be what it is, and a Count knob whose only correct value is one.

So this is the ordinary case with nothing to hold still. Twenty-two parameters against the Multitap's fifty, and none of them is a control that has to stay where it is.

## What is not here, and why

**Cross-feed.** Not omitted to keep the panel small, omitted because it could not be heard. A symmetric cross-feed rotates the pair and leaves their sum where it was (`dsp-core/src/effects/stereo_delay/README.md`), and with one time and one read the two lines already hold the same samples, so there is nothing for the rotation to act on: cross-feed at 0 and at 1 measure identical, to 0.000000. It is live on the Multitap only while Spread is at zero, and the [Dual Delay](../delay/README.md)'s is *per side*, for the same reason.

**Mod Stereo.** That control offsets one line's sweep against the other's. There is one line.

**A second time.** That is the [Dual Delay](../delay/README.md), and `every_preset_actually_uses_both_lines` is what keeps the two apart: a preset that sets both its lines alike is a mono delay on a dual panel, which six of them turned out to be.

## The panel

| Section | What it decides |
| --- | --- |
| Line | Time, free or locked to the host; Offset; Feedback; Damping; Diffusion |
| Medium | Which machine the repeats are pretending to be, and how much |
| Modulation | The sweep on the line, and the four controls that shape its curve |
| Ducking | How far the repeats step aside while the part is playing |
| Output | The wet-only filters, the blend and the level |

Damping and Diffusion are on the Line, being what a lap loses and how far it is smeared, and Medium is the device and how much of it, as it is on every front end in the suite ([Dual Delay](../delay/README.md) carries that argument). `CharacterSpine` still takes the damping cutoff as an argument in the audio, which is a coupling rather than a box.

**Diffusion** is the one of the two that does not dull anything: four allpasses in the feedback path smear each lap again, so a clean echo goes soft and then washes out. The repeats stay where Time put them whatever it is set to, which the loop-length correction in `dsp-core/src/effects/stereo_delay/README.md` is what makes true.

The filters are **wet only**, the dry path never reaches them, which is what the Wet prefix is for.

## Presets

All of them one line read once:

| Name | What it is |
| --- | --- |
| Slapback | One reflection, no loop at all |
| Quarter Note | Locked to the host, straight, dark enough to sit under a part |
| Dotted 8th | Locked at a dotted eighth |
| Tape Echo | Darker repeats with a transport's wobble |
| Bucket Brigade | An analog register, brightness following the time |
| Lo-Fi Digital | Eight bits inside the loop, so the grain accumulates |
| Diffused Quarter | Each lap smeared softer than the last, still on the beat |
| Ducked Eighth | A long feedback that steps aside for the part |
| Jungle 1 | A rack unit's starting point: one clean repeat at a fixed time, barely swept, even with the dry |

Out Gain is the one control no preset writes: a preset is a sound, and the output level belongs to the track.

The [Multitap](../multitap/README.md), the [Mega](../mega/README.md) and the [Lab](../lab/README.md) offer every one of these as well, under a heading naming this plugin, because each plays them exactly as this one does (ADR-0077). That is why the line stops at 1.2 seconds rather than the Dual Delay's two: it is the tap engines' range, `params::taps::time_range`, and a range that differed in any figure would also round a time written to it differently.
