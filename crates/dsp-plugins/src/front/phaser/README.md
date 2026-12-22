# Phaser

An allpass cascade and nothing else. Its notches sit where no delay can put them, which is why it is not a position on the Modulation panel's axis: `dsp-core/src/effects/README.md` is the derivation and `--bin phaser` the measurement, 0.35 to 0.42 comb coherence against the Flange preset's 0.983, with neither reaching the other by tuning.

Giving each its own plugin is the consequence of the next finding: the swept delay grew the controls a chorus actually needs, voices and bias and jitter and a shape axis, and a panel holding all of that beside a cascade is two instruments sharing a window.

The split is a host-contract change. The parameter ids, ranges and defaults are the ones Modulation's Phase section had, so a patch written there reads back identically here; the class id is not, so a saved session reaching for Modulation does not find this.

## Signal path

```text
 in L/R ─┬──────────────────────────────────────────────────────────────┐
         │                                                              ▼
         └─►(+)─► allpass cascade, two sections a notch ──┬──► × Depth ─►(+)─► × Out Gain ─► out
             ▲     break swept by the LFO: Centre, Span   │
             └──────────────── × Feedback ◄───────────────┘
           the right side reads the LFO Stereo later
```

- **The notches are interference.** The cascade alone only shifts phase; it is adding it to the dry that cancels where the two are half a turn apart. Depth is how much is added, so zero is the input untouched.
- **Feedback runs round the cascade**, not round the sum, which is what puts a peak beside each notch.

## The controls

**Notches, not stages.** Each section is a quarter turn at its break, so a null needs two of them and an odd count cannot reach the half turn. Exposing the pair count leaves nothing to round, which `every_notch_count_the_panel_offers_is_a_stage_count_the_cascade_keeps` holds. It is a row of buttons rather than a knob, because six values on a knob sit a fifth of a travel apart and the control reads as though it sticks.

**Depth is a sum, not a crossfade.** Zero is the input bit for bit and full depth is the deepest notch rather than the absence of one, because the notches *are* the interference between the cascade and the dry path. A crossfade's far end would sound like nothing, putting a dead zone where the most useful setting ought to be.

**Centre and Span, with Span in octaves**, because what the ear hears is the ratio. Half the span sits either side of the centre. The floor and ceiling belong to the cascade rather than to the controls, so the panel will offer a span the centre cannot carry, and what that costs is a sweep that pauses at the end: `a_sweep_wider_than_the_cascade_allows_stops_at_the_bound`.

**Shape is an axis, not a menu.** The places between triangle, sine and square are the point, and ADR-0029 wants a structural obstruction before a control becomes a mode. The readout names a landmark when the knob is standing on one, so the panel still says "Triangle". It arrived from Modulation's Phase section as an enum, which made the phaser the only one of the three whose shape could not be swept; changing `phshape` is a host-contract change and was made while the plugin was new enough for that to cost nothing.

**Span is the sweep's depth, and Depth is not.** The break frequency is the oscillator's one target, so Span sits in the LFO box beside Rate and Stereo, with Bias and Jitter under the picture as every other oscillator has them. Depth is how much cascade is summed against the dry, the effect's amount rather than the sweep's, so it stays with Centre and Feedback. Bias moves where the nulls rest inside the span without widening it, and both are held by `bias_and_jitter_reach_the_sweep`, which reads them off the component's own oscillator.

**Stereo reads in degrees**, as the tremolo's does, that being what a player means by "the other side of the cycle". Half a turn is the whole travel, because past it the two sides simply swap.

**Feedback puts a peak beside each notch**, which is what gives the sweep an edge to follow. The loop is open by default and the range stops short of unity; what bounds it is the loop gain and not a limiter, checked by `the_resonance_stays_bounded_at_the_top_of_the_feedback_range`.

## The scope

The curve is where the break frequency goes over one cycle, drawn from `notch_setting`, the same derivation `process` runs. Two derivations would be two chances to decide what a span or a skew means, and the picture would be a drawing of a plugin that does not exist.

**Hertz on a linear axis, and the asymmetry is the point.** A span of four octaves about 600 Hz reaches 2400 Hz up and only 150 Hz down, so the curve sits low in its box with a tall excursion above it. Drawing octaves would straighten that into a symmetric wave and quietly contradict the frequency readings beside the box. The delay's scope made the same call.

One cycle, not two. A sweep is a shape and nobody taps along to it; the tremolo draws two because a skewed cycle drawn once is a curve that happens to lean, and drawn twice it is a rhythm.

The box has a floor of half an octave either side of the centre. Without one it would auto-range, and then every span would fill it equally: a knob that changes the numbers beside the picture and nothing in the picture. With one, a shallow sweep looks shallow and no span at all is a straight line through the middle.

One curve per side that differs. With the sides together both read the oscillator at the same place, and drawing a curve twice over says there are two of something when there is one.

## Presets

Eight, arranged by how fast the notches travel rather than alphabetically, so the list reads as a walk along the one axis every phaser shares: parked first, then the slow sweeps, then the ones fast enough to be heard as a throb.

| Preset | What it is |
| --- | --- |
| Fixed Notch | No sweep. A comb to tune by ear |
| Wide Pad | Six notches crawling, sides apart |
| Even Sweep | The one most people picture |
| Script Phase | Two notches, no resonance |
| Block Phase | The same two with the loop closed |
| Jet | Six notches near the top of the feedback range |
| Vibe | Narrow, quick and leaning |
| Warble | Fast enough to be a texture |

The names say what a setting sounds like. None of them claims to be a particular unit.

Figures rather than a `dsp_core::Settings`, for the reason Modulation's presets are: a front end that is a chain over components has no engine for one to resolve against. Out Gain is absent on purpose, a preset being a sound and one that reached the output level undoing a level set for the track rather than for the patch.

Sync goes the other way and every preset turns it off. The rate is the patch, three of these are named for a speed, and with Sync on the division decides the rate while the knob carrying the preset's figure is not on the panel. `still_applies` reads Sync too, so a patch synced after the fact stops claiming the name.

`every_control_is_either_a_presets_business_or_declared_exempt` holds the contract from the other end: it walks `param_map` and asks the code what `apply` touched, so a control added later fails until someone declares which it is. The exemptions are Out Gain and Notch Div.

## Tempo sync lives in the Rate knob

Sync is a switch in the Rate cell's own upper-left corner, not a row elsewhere on the panel. The delay's Sync is a row because it speaks for two knobs at once; a sweep has one rate, so a row would put the cause a column away from the effect. It costs no height, a circle not reaching the corners of its own square and the end labels already taking the lower two.

The knob then shows the division rather than the hertz, which is what `dual_knob` does for the delay and the same argument: with Sync on the Rate knob is not in the signal path at all, and a control that turns and does nothing, saying nothing about why, is worse than one that visibly is something else. ADR-0029 is untouched, the mode being the `if` already in `process` and the panel reporting it.

A division faster than the sweep goes lands on the Rate control's top end. `TempoDivision::rate_hz` deliberately does not clamp, because the three sweeps do not share a range and a 1/32 at 200 bpm is 26.7 Hz, past all of them. The clamp lives where the range is known.

The scope draws the synced sweep, because the tempo `process` last saw is shared back to the panel. One derivation, so the picture cannot disagree with what is played.

## Still open

**Tap tempo.** A third time source, which turns the Free/Sync switch into a three-way choice and needs somewhere to put the taps plus a tapped-interval store that survives `reset`. The divisions then apply to a tapped tempo as readily as to the host's, which is the part that makes it worth having.
