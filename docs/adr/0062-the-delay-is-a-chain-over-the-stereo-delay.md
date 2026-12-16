# ADR-0062: The Delay front end is a chain over the stereo delay, and its taps are a grid

**Status** Accepted · **Date** 2026-12-15 · **Amends** [ADR-0053](0053-the-plugin-becomes-a-suite-of-front-ends.md) (which records the Delay front end as fifty-two parameters over five groups; it is now a chain and owns its own)

## Context

[ADR-0053](0053-the-plugin-becomes-a-suite-of-front-ends.md) split the plugin into a suite
and drew one distinction inside it: a front end is either a *chain over the core*, assembling
the components it needs, or a *view of `Engine`*, composing parameter groups and resolving
through the shared engine. Tremolo, Micropitch, Modulation, Phaser and Spring are chains. The
Delay was a view, and its module header named the reason:

> the `Circulating Delay` preset: it is a delay-family preset that runs *entirely* on the
> FDN, at eight lines and a ping-pong ring with the stereo delay silent. A front end built on
> `StereoDelay` alone could not play it.

That cost forty parameters. The Delay held five groups it never showed — the network's
interior, the tremolo, the feed matrix, the gate and the detuner — at their defaults for the
life of the instance, because the shared resolve reads every group whether or not a panel
offers one. It also cost a rule that had to be enforced by a test:
`no_delay_preset_needs_a_group_the_panel_hides`, because writing a parameter the host never
registered trips a debug assertion in the wrapper rather than being ignored.

Two things then changed the premise.

**The circulating layout turned out to be reachable on one line.** Issue #25 chased the
PCM70's Circular Delays for some time on the assumption that the preset needs a second
recirculating tap, and measured its way to the opposite conclusion: the trick is that the
loop is the *whole cluster* rather than its first step. Put the base read at the end of the
pattern and the earlier arrivals at negative spacings — shorter reads on the same line,
causal, and supported since R74. The measured train is 292 ms right, 584 left, 876 centre,
then 1168, 1460, 1752, hard panned throughout and 6 dB a lap. Nothing a delay is asked to do
needs a network.

**The thing that was actually missing was a control surface.** `Tap` has been public, and
`set_taps` has taken a slice rather than a spine, specifically so a layout like that could be
written — and no panel ever exposed it. `TapSpine`'s three axes describe even trains: its
gains fall monotonically from unity and its pans are a fixed alternation, so "two hard-panned
taps and a centre one with the first trimmed 3 dB" is not a point in that space. The sound
was reachable from a preset's literal `Settings` and unreachable from any knob.

## Decision

**The Delay front end is a chain over `StereoDelay`.** It owns its parameters outright, holds
no groups, and composes the delay, a ducker and an output stage. The Continuum and Tail
columns leave the panel with the network they belonged to.

**Its taps are a grid, not a spine.** Four taps, four controls each — Spacing, Level, Pan and
Send — laid out as the Modulation front end's voices are, with Count and Spread as the two
globals. `depth_scale` and `phase_turns` stay off the panel: they are the tri-chorus voice
case rather than the echo-train one, and Modulation already exposes them.

**The settings-to-delay mapping moves to `dsp-core`.** `controls::delay::DelaySetting` holds
every setting a stereo delay has and applies them; `Settings::apply_to` builds one and
delegates. There are two callers now and there was nearly a second implementation, which is
the drift [ADR-0044](0044-the-chain-lives-with-the-components-not-with-the-plugin.md) exists to
prevent. It sits in `controls` rather than beside the component because applying it reaches
sideways into `CharacterSpine`, and `effects` may not reach up into `controls`.

`DelaySetting` carries the tap array and a count, where `Settings` keeps the three spine axes
and fills the array through `with_tap_spine` on its way through. The instrument keeps the
axes it had; the front end that needs the layout writes the grid.

## Alternatives

**Keep the engine view and hold the continuum and tail at their delay defaults.** Smaller
diff, and the preset machinery would not have moved. Rejected: it keeps a front end carrying
an FDN it can never use, which is the cost this record is about, and the held-group rule with
it. The parameter count would have gone up, not down.

**Keep a single Reverb Out knob so the network stays dial-able behind the repeats.** This
would have kept all twelve delay-family presets playable unchanged. Rejected as a
half-measure: one reverb control with nothing to shape it is a worse answer than either end,
and `Bucket Brigade` at 0.18 of a tail is a sound the Reverb and the Lab both still offer.

**Expose all six of `Tap`'s fields.** Rejected for now: twenty-four parameters for the grid
against sixteen, and the two left out have no echo-train meaning. They can be added without
moving anything if a sound asks for them.

## Consequences

The Delay is forty-seven parameters of its own, against fifty-two over five groups, and
every one of them is on the panel —
`every_control_is_either_a_presets_business_or_declared_exempt` walks `param_map` and says so.
`no_delay_preset_needs_a_group_the_panel_hides` is gone with the groups it guarded.

**Two presets did not come across.** `Dual Mono Delay` and `Circulating Delay` are network
sounds — one is a two-group ring at 0.45 of tail, the other runs entirely on the FDN — and a
front end with no network cannot honestly carry them. Both still load in the Lab, which shows
every family. `Circular Delays`, which was the argument for this front end owning an FDN,
came across and needs nothing but the grid; `circular_delays_lands_its_three_arrivals_on_one_line`
checks the three arrivals, their sides and the trim.

**A saved session keeps what its ids match.** The VST3 class id and the CLAP id are unchanged,
because this is still the Delay. The parameters inside it moved: a host matches by id, so the
controls that survived keep their values and the rest arrive at their defaults. The continuum
and tail ids are simply gone.

**The resolve reads the Range control and not the atomic beside it.** `range_state` exists for
the two time formatters, which are closures with no parameters to read. Resolving through it
made every millisecond played depend on something else having refreshed it first, and it cost
a preset in exactly that way: `Circular Delays` asks for 876 ms on the Long range and landed
at 175 ms, which is the same fraction of Short, with the knob reading 876 throughout. The
test leaves the atomic deliberately wrong.

**What is still missing is diffusion.** The forum account the PCM70 preset is usually quoted
from calls it "the real magic" — the repeats getting fuzzier each lap, smearing transients.
The FDN has per-line Schroeder diffusion inside its loop and `StereoDelay` has none; the
nearest thing here is Character In Loop, which accumulates grain per repeat. It is buildable
from `primitives::allpass` without touching the network, and it is not built. That is its own
ticket, with its own measurement.
