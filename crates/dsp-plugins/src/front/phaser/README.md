# Phaser

An allpass cascade and nothing else. Its notches sit where no delay can put them, which is
the whole reason it is not a position on the Modulation panel's axis.

## It is not a comb, and that is why it is its own plugin

A comb nulls at `(2k+1)/2tau` — evenly spaced, every null a fixed multiple of the first. An
allpass cascade nulls where its accumulated phase passes an odd half turn, which is `arctan`
in frequency and so at ratios no delay produces. `dsp-core/src/effects/README.md` is the
decision and `--bin phaser`
is the measurement behind it: 0.35 to 0.42 comb coherence against the Flange preset's 0.983,
and neither reaches the other by tuning.

Carrying both in one plugin was the consequence of that finding. Giving each its own is the
consequence of the next one: the swept delay grew the controls a chorus actually needs —
voices, bias, jitter, a shape axis — and a panel holding all of that beside a cascade is two
instruments sharing a window rather than one instrument.

The split is a host-contract change. The parameter ids, ranges and defaults are the ones
Modulation's Phase section had, so a patch written there reads back identically here; the
class id is not, so a saved session reaching for Modulation does not find this.

## Notches, not stages

Each allpass section is a quarter turn at its break frequency, so a null needs two of them.
A stage count therefore has a wrong answer — an odd one cannot reach the half turn a null
needs — and exposing the pair count leaves nothing to round.
`every_notch_count_the_panel_offers_is_a_stage_count_the_cascade_keeps` stands over that.

Notches is a row of buttons rather than a knob. Six values on a knob sit a fifth of a travel
apart and the control reads as though it sticks.

## Depth is a sum, not a crossfade

Zero depth is the input bit for bit, and full depth is the deepest notch rather than the
absence of one.

This is not the arrangement most mix controls have, and the reason is structural: the
notches *are* the interference between the cascade and the dry path. A cascade at full wet
has no notches at all — it is an allpass, and an allpass passes everything. So a crossfade's
far end would sound like nothing, and the control would have a dead zone where its most
useful setting ought to be.

## The sweep is geometric

Centre and Span, with Span in octaves. Hertz would be the wrong unit for it: a span that is
right at 200 Hz is inaudible at 2 kHz written in hertz, because what the ear hears is the
ratio.

Half the span sits either side of the centre, so four octaves is two up and two down, which
is sixteen times the frequency across the sweep. `swept_break_hz` is that mapping and it is
public for the reason `swept_position` is — the picture has to ask it rather than write it
out a second time.

The floor and ceiling belong to the cascade, not to the controls, so the panel will offer a
span the centre cannot carry. What that costs is a sweep that stops moving at the end, which
is audible as a pause and is the honest outcome rather than a silently narrowed span.
`a_sweep_wider_than_the_cascade_allows_stops_at_the_bound` fixes it.


## Shape is an axis, not a menu

Triangle, sine and square are places to stand on one knob, not three entries in a list.
The places between them are the point: ADR-0029 wants a structural obstruction before a
control becomes a mode, and there is none here — the LFO's own shape control is continuous
and the named shapes are positions on it (R78). The readout names a landmark when the knob
is standing on one, so the panel still says "Triangle".

This was a menu until it was not. The parameter came over from Modulation's Phase section
as an enum, which made the phaser the only front end of the three whose shape could not be
swept; the tremolo's and the chorus's were knobs already. Changing it is a host-contract
change for `phshape` — an enum and a float do not read back as each other — and it was made
while the plugin was new enough for that to cost nothing.

Stereo reads in degrees for the same reason the tremolo's does: that is what a player means
by "the other side of the cycle". Half a turn is the whole travel, because past it the two
sides simply swap.

## Feedback puts a peak beside each notch

The loop is open by default. Closing it pulls a resonant peak up next to every null, which
is what gives the sweep an edge to follow and what turns a phaser from filtering into
something that reads as pitch travelling. The range stops short of unity; what bounds it is
the loop gain and not a limiter, and
`the_resonance_stays_bounded_at_the_top_of_the_feedback_range` is the check.

## The scope

The curve is where the break frequency goes over one cycle, drawn from the same derivation
`process` runs on — `notch_setting` once, read by the audio and by the picture alike. Two
derivations would be two chances to decide what a span or a skew means, and the picture would
then be a drawing of a plugin that does not exist.

**Hertz on a linear axis, and the asymmetry is the point.** A span of four octaves about 600
Hz reaches 2400 Hz up and only 150 Hz down, so the curve sits low in its box with a tall
excursion above it. Drawing octaves instead would straighten that into a symmetric wave and
quietly contradict the frequency readings beside the box. The delay's scope made the same
call for the same reason.

One cycle, not two. A sweep is a shape and nobody taps along to it; the tremolo draws two
because a skewed cycle drawn once is a curve that happens to lean, and drawn twice it is a
rhythm. Nothing here is a rhythm.

The box has a floor of half an octave either side of the centre. Without one it would
auto-range, and then every span would fill it equally — a knob that changes the numbers
beside the picture and nothing in the picture itself. With one, a shallow sweep looks
shallow and no span at all is a straight line through the middle.

One curve per side that differs. With the sides together both read the oscillator at the
same place, and drawing a curve twice over says there are two of something when there is
one.

## Presets

Eight, arranged by how fast the notches travel rather than alphabetically, so the list reads
as a walk along the one axis every phaser shares: parked first, then the slow sweeps, then
the ones fast enough to be heard as a throb rather than as a movement.

| Preset | What it is |
| --- | --- |
| Fixed Notch | No sweep. A comb to tune by ear |
| Wide Pad | Six notches crawling, sides apart |
| Small Stone | The one most people picture |
| Script Phase | Two notches, no resonance |
| Block Phase | The same two with the loop closed |
| Jet | Six notches near the top of the feedback range |
| Vibe | Narrow, quick and leaning |
| Warble | Fast enough to be a texture |

The names are of the machines these settle near, not claims to be them. A four-stage cascade
with no feedback is the shape a Phase 90 has; what a particular unit did with its op-amps is
not in here and is not claimed to be.

Figures rather than a `dsp_core::Settings`, for the reason Modulation's presets are: a front
end that is a chain over components has no engine for one to resolve against, which is issue
#74. Out Gain is absent on purpose — a preset is a sound, and one that reached the output
level would undo a level set for the track rather than for the patch.

Sync goes the other way and every preset turns it off. The rate is the patch, three of these
are named for a speed, and the section below is why leaving it on would mean loading a speed
nobody wrote under a name that claims one: the division decides the rate and the knob
carrying the preset's figure is not on the panel. `still_applies` reads Sync too, so a patch
synced after the fact stops claiming the name.

`every_control_is_either_a_presets_business_or_declared_exempt` holds that contract from the
other end: it walks `param_map` and asks the code what `apply` touched, so a control added
later fails until someone declares which it is. The exemptions are Out Gain and Notch Div.

## Tempo sync lives in the Rate knob

Sync is a switch in the Rate cell's own upper-left corner, not a row elsewhere on the
panel. The delay's Sync is a row because it speaks for two knobs at once; a sweep has one
rate, so a row would put the cause a column away from the effect. It costs no height — a
circle does not reach the corners of its own square, and the end labels already take the
lower two.

The knob then shows the division rather than the hertz, which is what `dual_knob` does for
the delay and the same argument: with Sync on, the Rate knob is not in the signal path at
all, and a control that turns and does nothing, saying nothing about why, is worse than one
that visibly is something else. ADR-0029 is untouched — the mode is the `if` already in
`process`, and the panel is reporting it.

A division faster than the sweep goes lands on the Rate control's top end.
`TempoDivision::rate_hz` deliberately does not clamp, because the three sweeps do not share
a range; a 1/32 at 200 bpm is 26.7 Hz, past all of them. The clamp lives where the range is
known.

The scope draws the synced sweep, because the tempo `process` last saw is shared back to
the panel. One derivation, so the picture cannot disagree with what is played — the same
reason `notch_setting` exists at all.

## Still open

**Tap tempo (R62, issue #23).** A third time source, which turns the Free/Sync switch into
a three-way choice and needs somewhere to put the taps plus a tapped-interval store that
survives `reset`. The divisions then apply to a tapped tempo as readily as to the host's,
which is the part that makes it worth having.
