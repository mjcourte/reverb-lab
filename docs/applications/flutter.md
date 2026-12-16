# Claude

# Flutter

A compressor with an oscillator inside its detector. The compression is ordinary and meant
to be good on its own; what the plugin is for is the sweep on top of it.

## A tremolo the signal has to earn

A tremolo placed after a compressor is a gain with a clock. It runs at the same depth
whether the part is loud or quiet, whether anyone is playing or not, and it ignores the
music entirely — which is sometimes what you want and is not what this is.

Put the oscillator **inside** the compressor and it can only move what the compressor is
already moving. Below the threshold there is no gain reduction, so there is nothing to
sweep and the signal passes untouched. Above it the flutter grows with how hard the part is
being driven. The depth therefore follows the playing rather than the bar line, and
silence stays silent.

`--bin flutter` measures that directly, and has the figures: a level below the threshold's
lowest excursion shows no gain reduction and no added envelope movement at any sweep, while
the same sweep at successively higher levels earns steadily more as the reduction
deepens. `a_signal_below_the_threshold_does_not_flutter_however_wide_the_sweep` is where
that is pinned.

## Two destinations, one oscillator

The sweep reaches two places and they do very different amounts of work.

**Sweep** walks the threshold, and it is the control. Moving the threshold moves where the
gain reduction is heading, so it moves the output, on every kind of program `--bin flutter`
drives it with.

**Release Flutter** walks the release time, and it measures as almost nothing, at any
depth and on every program tried. That is not a tuning problem. Release governs how
*fast* gain reduction recovers and not where it is recovering to, so on material that
recovers fully between events it changes the journey and leaves the destination alone.
It is kept, labelled honestly, because it is the obvious thing to try and the
measurement needs something to point at. The engineering log has the full retraction.

One oscillator drives both, with a depth each and one Rate, Shape, Skew, Bias and Jitter
between them. That is the arrangement the Reverb's network already uses for its three
modulators: one gesture, several destinations, and no mode deciding which is live
(ADR-0029). Jitter is the one worth reaching for — a periodic flutter beats against the
material, and enough jitter turns it into a wow with nothing to lock onto.

## Why it is not the Lab with a preset

The Lab's dynamics are a ducker keyed on the input: it moves one gain by a fixed amount
when the key signal is present. Nothing in it has a threshold, a ratio or a knee, so there
is no curve for a sweep to walk and no setting of that engine which reaches this. A chain
over `dsp_core::Compressor`, not a view (ADR-0053).

## The scope

The box above the Flutter controls draws the threshold against time, in the same decibels
the Threshold knob reads, over one cycle of the Rate. It spans the sweep's whole range
rather than the sweep in play, so the height of the trace is the depth -- a picture that
fitted itself to its contents would draw every depth the same size.

With Sweep shut the trace is flat, which is the honest picture rather than a broken one:
nothing is moving, and the Waveform controls really do nothing until there is a sweep for
them to shape. Release Flutter has no trace for the same reason. It moves a rate rather
than a level, and drawing it would be claiming an effect it does not have.

## The presets

Six, and the first one has the sweep shut. A plugin whose presets all flutter would hide
the fact that it compresses perfectly well without it, and leave nowhere to go back to.
None of them writes Release Flutter, for the reason above.
