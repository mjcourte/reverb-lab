# 0036. The output limiter guarantees a ceiling rather than sounding good

Accepted.

## Context

Nothing bounded the output. Output Gain is a plain multiply with 12 dB of range above
unity, Character's saturator sits inside the feedback loop where it can be driven by
feedback rather than by input level, and Freeze deliberately bypasses the loop's losses.
Each of those is a reasonable control on its own and the combination can leave the plugin
well past full scale, which is not a setting anyone chose.

R59 posed the design question as a fork, and it is the fork this project keeps meeting: a
limiter whose threshold sits below its ceiling is a compressor doing a limiter's job and
is heard on everything, while one whose only level is the ceiling does nothing at all
until the output would have clipped. The two want different defaults, different control
sets and different names.

## Decision

The second kind. The limiter is insurance, so it has one control — the ceiling — no
bypass, and no threshold distinct from that ceiling.

No bypass, because a ceiling at 0 dBFS already is one: at that setting the only sample it
touches is one that would have clipped, and a switch to turn off protection against
clipping is a switch to choose clipping. `MAX_CEILING_DB` is therefore 0 and the parameter
cannot be set above it.

There is no lookahead, and gain reduction is consequently computed from the very sample it
is applied to. That makes the bound exact rather than approximate: the output cannot
exceed the ceiling at all, ever, which is the only property insurance is actually asked
for, and `the_output_never_exceeds_the_ceiling` tests it against input fifty times over
the ceiling at four settings.

## Consequences

The attack is instant, so a sustained overload is distorted rather than ducked smoothly —
the gain follows the waveform instead of its envelope. This is stated in the module header
and in the hover text rather than hidden, because it is the honest price of the guarantee
and it is only paid by settings that were already past full scale.

Release is fixed at `RELEASE_MS` rather than exposed. A control there would mostly be a
way to choose between two bad outcomes: fast enough to distort a sustained overload, or
slow enough that one loud sample ducks the next syllable.

The detector is the stereo pair's peak and the gain is shared, for the reason the gate
gives in its own header — a per-channel gain moves the image every time one side is
louder, and a limiter that pans the mix on transients is worse than one that is heard.

A lookahead buffer would buy transparency at the price of reported latency on a plugin
that currently has none. That is a separate decision with a user-visible cost, and R59
now records it as the open half rather than treating it as a refinement of this one.
