# 0069 — The channel menu says what arrives, and nothing else

## Status

Accepted. Supersedes the four-way `ChannelMode` the delay panels carried.

## Context

Every delay panel carried a four-way menu: Mono → Mono, Mono → Stereo, Stereo → Stereo,
Dual Mono. It answered three questions at once — sum the input, sum the output, keep the
sides apart — and two of those are things the patch already decides.

Measured, one plugin at a time, by rendering the same impulse through every mode and taking
the largest sample the output moves:

| Plugin | Mono → Mono against Mono → Stereo | Dual Mono against Stereo → Stereo |
| --- | --- | --- |
| Mono Delay | 0.000000, and 0.000021 with Jitter at full | 0.000000 |
| Multitap | live, and the pan row reaches it | 0.000000 |
| Mega | live, and the pan row reaches it | 0.000000 |
| Dual Delay | live, and nothing else reaches it | live, and cross-feed 0 reaches it |

The Mono Delay's two sides are one line at one time with no pans and no cross-feed, so its
output is already identical on both sides and summing it is a no-op; the −93 dB figure is
Jitter de-correlating the two lines' modulation by a hair. The tap delays have no
cross-feed at all, so there is nothing for Dual Mono to isolate.

That leaves one position that was carrying its weight in a way nothing else reaches: Mono →
Mono on the Dual Delay, which is the only delay with no pan or width control.

## Decision

The menu is **Input: Mono or Stereo**. It decides whether the two incoming channels are
summed before the line, and nothing else.

Width is the patch's: the tap delays' pans and Spread, the Dual Delay's two times and its
cross-feed pair. Independence is the patch's too — the two Dual Delay presets that wanted
it (`Dual Mono Delay`, `Dual Digital`) now say `cross_l: 0.0, cross_r: 0.0` in their own
figures rather than relying on a mode to overrule a knob behind the user's back.

The engine's [`Channels`] keeps all four combinations. It is the vocabulary `dsp-measure`
works in, and a measurement of one combination is not a measurement of another. What
narrowed is what a *panel* offers.

## Consequences

A mode no longer moves a control the panel is showing. The Dual Delay's Cross L and Cross R
were greyed out in Dual Mono, which is a dial that looks disabled for a reason living in a
different box; both are now always live.

The Dual Delay lost its only way to sum the wet to mono in one move. It is the one real
casualty and it is worth a Width control rather than a menu entry, because a width that
only has two values is the problem this record is about.

Saved patches that stored Mono → Mono now load as Mono, and Dual Mono as Stereo. The two
presets that used Dual Mono carry the cross-feed figures instead, so they sound the same.
