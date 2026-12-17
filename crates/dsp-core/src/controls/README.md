# controls

The control macros: one axis each, driving several settings through staged knees. Density
walks the network from a delay to a wash, tone sets the decay's colour, and `character/`
carries a flavour and an amount with its own README beside it. `delay.rs` is the same idea
applied to the stereo delay rather than the network.

This is the only tier allowed to reach sideways into several components at once, which is
the whole point of it. There is deliberately no `Macro` trait: what they share is testing,
and that lives in the test-only `checks` module.

## Decisions

### Drive six structural settings from one density control, staged not parallel

The network has six structural controls — line count, scatter, per-line diffusion, input
diffusion, pan spread, modulation depth — plus per-line overrides. Exposed individually that
is roughly 400 values, which is not a musical instrument. They are also not independent in
any useful way: the settings that sound good form a one-dimensional curve. One `density`
control is the arc length along that curve.

**The curves are staged, not parallel, and the staging is the reason this is a module rather
than six `lerp` calls.** Scatter opens first, because it is the actual delay-to-reverb axis:
it turns independent taps into a network. Per-line diffusion follows, since smearing a
still-isolated tap only makes one blurry echo. Input diffusion comes last of the three
because it costs transient definition, which a listener notices first and forgives least.
Modulation arrives only once the tail is dense enough for pitch movement to read as shimmer
rather than wobble.

**Ramping everything together** gives a half-scattered, half-diffuse mush in the middle that
is neither a delay nor a reverb. **Putting decay, size, tone or character on the spine** was
rejected: those are the *deviations* a user makes to own a sound. Tone especially — a bright
cloud and a dark cloud are equally dense, so putting damping here would darken the reverb for
no stated reason.

`Lines (Max)` becomes a CPU ceiling rather than a sound control, since the spine makes its
whole journey within whatever ceiling is set. The clean end must stay genuinely clean:
density 0.0 to 0.2 never reaches the mixing threshold, which is what makes it a delay rather
than a thin reverb. `--density-sweep` prints the staging and is what the header diagram is
drawn from.

The ordering has since become load-bearing for a second reason nobody intended.
`scatter_leads_diffusion_all_the_way_along` is what keeps the decay calibration's spread from
being user-visible, as `../fdn/README.md` records, so weakening the guard on this record's
reasoning alone would reopen a fault in a different control.

### Keep in-loop damping above 7 kHz so the tail does not throb

Certain dark presets were reported as "throbbing". The three settings involved — loop
damping, bass multiply, its crossover — are not independent in practice and answer one
question between them: does the tail darken, and does the bottom hang over? So: one tone
axis, warm at 0 to even at 1, fitted through what the presets already asked for so the
landmarks keep their character, and loop damping stops at 7 kHz and never goes below.

**Letting the dark end go darker is the thing being refused.** Damping inside the feedback
loop shortens the HF decay, so what is still sounding after a second is narrowband — and a
narrowband envelope fluctuates far more than a broadband one, because a short window of it
holds fewer independent samples. Heavy loop damping *is* how a tail comes to throb, and the
presets that reached for it were exactly the ones reported.

**Folding brightness into the same control** was rejected, because darkness taken outside the
loop costs nothing: a post filter changes timbre and leaves the decaying band as wide as it
was. So tone shapes the decay's colour and the post low-pass handles plain brightness. Two
different things, which is why they stay two controls.

The dark end looks timid for a control named for darkness, and that is the point. Every leg
is geometric, because all three quantities are ratios: a factor matters, an offset does not.
`--bin throb` measures envelope fluctuation against in-loop damping and post-filter cutoff.

### The region space's third axis is effective brightness, not in-loop damping

The record above and the region table were each right and together left a hole. Moving
darkness out of the loop meant Hall went from 4 kHz of loop damping to a 6 kHz post filter,
and Cathedral to mild loop damping with a 2.2 kHz post filter, with measured throb falling
from 17.0 % to 12.1 % at equal or greater darkness. **The region table did not follow.** Its
third axis was the in-loop damping cutoff, and the Hall and Cathedral centres kept the
pre-migration figures of 4 kHz and 2.5 kHz. The tone macro spans 7-18 kHz, so those two
centres were outside what the controls could express.

Measured by sweeping the controls, seven of the nine landmarks were reachable. Hall's closest
approach was 1.009 and Cathedral's 1.857, where containment needs 1.0 or less. Both misses
were *entirely* the damping term: `log2(7000/4000)/0.8` is 1.0092 and `log2(7000/2500)/0.8` is
1.8568, matching the measurements to four decimals, so the density and size centres were
already exactly reachable. The region row and the map could therefore never name two of the
nine landmarks, and the Hall and Cathedral presets sat outside the regions they are named for.

So the axis is **effective brightness**: the lower of the in-loop damping cutoff and the post
low-pass, because the darker filter decides what is still audible. `Coord::new` takes both
filters and does the `min`. The centres do not move — in-loop spans 7-18 kHz and the post
filter 1-20 kHz, so effective brightness spans 1-18 kHz and every centre is inside it. With
the presets exactly as they ship, Hall lands at distance 0.731 and Cathedral at 0.231.
`Region::apply_to` returns the post low-pass the caller must apply, and is `#[must_use]`,
because an `Fdn` cannot hold a region's brightness by itself.

Four alternatives were rejected, and the first is the instructive one.

**Express the axis in tone-macro units.** This was the first suggestion and it sounds like the
principled move — put the space in the units of the controls that exist. It would bake the
7 kHz floor into the space and make Hall and Cathedral unnameable *by construction*, turning
the bug into the specification. **The axis had the wrong quantity, not the wrong units.**

**Drop to two axes, density and tone.** Rejected on measurement. Plate sits at density 0.97
and Cathedral at 0.95; size tells them apart at 0.7 against 2.0, as it does Hall and Chamber.
Collapsing the axis would merge landmarks and break the falsifiability check the module is
built on.

**Fix the throb instead, so the loop can darken.** Rejected on measurement. Sweeping
modulation depth at Cathedral's settings moves throb from 17.9 % to 16.3 % at twice the
shipped maximum depth, non-monotonically — 0.35 ms reads 18.4 %, worse than no modulation.
Damping moves the same figure from 17.9 % to 8.0 %. Modulation smears modes; it cannot put
back bandwidth that damping removed.

**Move the centres up into the reachable band.** Rejected: it would make Hall and Cathedral
brighter than any hall or cathedral, to work around a limit that only applies inside the loop,
when the darkness is available outside it.

Taking darkness outside the loop is not a compromise but strictly better on both axes:
2500 Hz in-loop alone measures 18.4 % throb at an HF share of 0.717, while 9000 in-loop with a
2200 post filter measures 13.4 % at 0.509 — darker *and* smoother.

The falsifiability check had to learn brightness. It compares echo density and mixing time,
both blind to a post filter, so with the dark end moved outside the loop Hall and Cathedral
measured as one region with two names. The signature now carries measured brightness as well.
That measure, `hf_share`, is confounded: a tail's spectrum comes from the network as much as
from the filters, so it is not monotonic in cutoff — Slapback at 8 kHz reads 0.619 against Plex
at 6 kHz reading 0.689. It is only ever asked to separate pairs already alike in density and
timing, which is the job it can do. Its threshold is load-bearing: Hall and Cathedral differ by
0.076 against a 0.05 limit, so at the 0.08 used for the density axes they would merge.

**What was missing all along was a reachability test.** `--regions` checked that the landmarks
measure differently from one another, which says nothing about whether you can get to one. A
test now sweeps the controls and asserts every landmark is inside their reach:
`every_region_is_reachable_with_the_controls`.

### The bass shelf stays first order

The first-order low shelf at a 400 Hz crossover delivers 1.82x of a requested 2.0x at 125 Hz,
which raised the question of whether the gradient is limiting in practice and whether a
steeper shelf should be offered. The figure is correct and the filter is behaving, so the
question is entirely about whether the shortfall matters. Measured at a 2 s request with
6 kHz damping, the achieved multiplier at 125 Hz against a 2.011 s baseline:

| requested | crossover 400 Hz | crossover 1600 Hz |
|---|---|---|
| 0.25x | 0.375x | 0.284x |
| 2.0x | 1.807x | 1.964x |
| 4.0x | 3.197x | 3.858x |

It stays first order, and no steeper option is offered. Four things decide it.

**The gradient is not a ceiling on the amount.** Raise the crossover and the stated multiplier
arrives: 1.96 of a requested 2.0, and 3.86 of 4.0. What a first-order shelf costs is not depth
but the sharpness of the boundary — the two controls are coupled, and the amount is already
reachable with the controls that exist.

**The original diagnosis has the geometry backwards.** "Well below the crossover" is where the
shelf does deliver its full gain. At a 400 Hz crossover, 125 Hz is 1.7 octaves down, which is
*inside* a first-order transition rather than below it, because that transition spans several
octaves. The partial reading is the near field of the knee, not the asymptote.

**Nothing shows the figure to anyone.** The shelf is driven only by `ToneSpine`; there is no
user-facing bass-multiply or crossover parameter. The multiplier is an internal spine
coordinate, tuned against the resulting tail rather than against its own nominal value, so there
is no label for the shortfall to falsify. In the range actually shipped the warm end asks 1.8x
at 240 Hz and delivers 1.52x at 125 Hz, and the even end asks 0.9x at 450 Hz and delivers
0.900x — exact, because a multiplier near unity needs almost no shelf gain and the gradient has
nothing to erode.

**A steeper shelf would risk the guarantee that makes the control safe.** The shelf sits
*inside* the feedback loop, and `set_bass_multiply`'s stability argument is one line: total
low-frequency loop gain is `g^(1/m)`, below unity for any positive `m` whenever `g` is. It holds
because the shelf's gain is bounded and monotonic. A second-order shelf with any resonance near
the knee puts loop gain above the calibrated per-pass value in a narrow band, which is precisely
what the calibration protects. **This is the in-loop analogue of the damping floor: a filter in
the loop is not free to have whatever response is convenient.**

If a deeper low-frequency rise is ever wanted, there are three octaves of unused range between
the shipped 1.8x and the 4.0x clamp, plus the crossover, before the gradient becomes the binding
constraint. Reach for those first; the filter order is the last thing to change, not the first.

## Retracted

### Asynchronous per-line modulation rates change nothing measurable

Not implemented, and this is the record of why — because "sixteen LFOs at slightly different
rates" is an obvious improvement anyone would reach for again, and the first operating point
anybody tries may well tell them it worked.

The line modulation is one oscillator read at sixteen phase offsets, so every line sweeps at
the same rate. Several slow oscillators at slightly different rates is the standard answer to
that, and it is a few lines of code. The design stance argued against it on principle — what
decorrelation needs is independent *phase*, not independent *rate*, and independent rates
matter only when the goal is genuinely incoherent wobble, as on tape — but that was reasoning,
not evidence, and `--bin ringing` measures exactly what the change should improve.

A prototype gave each line its own oscillator, with rates spread symmetrically about the
requested one by a single `spread` control. At spread 0 it reproduced the shipped figures
exactly, so the comparison was fair. At the first operating point tried — small, bright, dense
— it looked like a clear win: peakiness 33.2 % against 27.0 %, better than the 29.6 % of an
ideally diffuse reference.

**It was not a win. It was one draw against another.** Averaged over seven nearby sizes, each
of which moves every prime delay length and so gives an independent mode layout, every
difference falls inside the measurement's own scatter:

```text
 operating point     spread 0.0      spread 0.3    difference
 plate-ish          30.7 +/- 4.1   29.0 +/- 2.7      -1.6
 hall, dark         24.8 +/- 2.2   24.5 +/- 2.1      -0.3
 cathedral          19.8 +/- 3.1   20.6 +/- 2.2      +0.8
 room               39.1 +/- 4.2   38.8 +/- 4.4      -0.3
```

The apparent six-point win at the first point shrank to 1.6 against a scatter of 3.4. The
33.2 % was a high draw and the 27.0 % a low one, from the same distribution.

**The tool that nearly sold the change is the thing that got fixed.** `ringing` printed single
captures, and a single capture of this metric moves about four points for no change in setting.
It now averages over several sizes and prints the scatter beside every figure, and its "as
shipped" line reads the spine instead of carrying a hand-written depth that had gone stale by a
factor of thirteen. One figure quoted from it elsewhere — the 29.9 % in `MAX_MOD_DEPTH_MS`'s own
docs — was likewise a single draw, and now carries its scatter.

Averaging also showed what single draws had hidden, and it is the more useful result:
**modulation depth does not merely lower peakiness, it collapses the scatter.** From no
modulation to 0.7 ms, peakiness goes 46.1 +/- 13.7 to 28.0 +/- 1.1. Unmodulated, how smooth the
tail is depends on where the modes happen to fall; modulated, every layout reads the same. That
is a stronger statement than the one this set out to test.

### A capture that is shorter than the band it measures reads low

Measuring the bass shelf needs a capture that outlasts the band being fitted. The tool's
default was `t60 * 2`, which truncates exactly when bass multiply is up: at 4.0x the 125 Hz
band read 6.02 s on a 4 s capture against 6.43 s on a long one, and 6.89 s against 7.76 s with
the crossover raised. `measure` now scales its default capture by the multiplier. **Two of the
figures in the record above would have been a ninth low without that fix.**
