# Multitap Delay

One delay line read from four places, each placeable in time, level, image and sweep.

## Signal path

```text
 in L/R ─┬─────────────────────────────────────────────────────────────────── dry ─────────────────┐
         │                                                                                         │ × (1 − Mix)
         └─► Input ─►(+)─► line ─┬─► T1…T4: Time × Tap + Offset, each swept at its Depth and Phase   │
                      ▲          │        └─► × Level ─► Pan (by Spread) ─► Σ ─► Character* ─► Wet HP/LP ─► Ducking ─►(+)─► × Out Gain ─► out
                      │          │                                                                       key: dry  × Mix
                      │          └─► bus = base read + Σ tap × Send ─► Diffusion ─► Damping ─► Character* ─┐
                      └─────────────────────────────── × Feedback ◄─────────────────────────────────────────┘
```

- **What is heard and what goes round are separate reads.** A tap's Level is how loud it comes out, and its Send is how much of it joins the loop. Each lap is then a mixture of arrivals rather than one of them.
- **Send is a share and not an addition.** The bus is normalised so the round trip is Feedback whatever the sends are, and raising them cannot make the loop run away (`dsp-core/src/primitives/multitap/README.md`).
- The loop's own order, and where `*` Character goes, are the Dual Delay's: [Dual Delay](../delay/README.md).

## Why it is its own plugin

It was half of the Delay. `StereoDelay` holds the taps as extra reads on each line, so one panel could carry two independent times and the grid at once, and the result is unusable in a specific way rather than merely crowded: a tap's read position is per channel while its image is not, so with two different times every tap is heard twice, at one point in the image, at two different times (`dsp-core/src/effects/stereo_delay/README.md`). Holding the two times equal is the fix, and holding them equal is what this plugin *is*. `../README.md` is the record.

Two grid rows exist only because the second time left: **Depth** and **Phase** a tap. Four taps a third of a turn apart at four depths is a tri-chorus, which one delay line otherwise cannot be.

## The line

| Control | What it is |
| --- | --- |
| Time | Where the base read sits, up to 1.2 seconds |
| Sync, Div | The same time as a note division of the host tempo |
| Offset | Moves every arrival later by a fraction of the time, while the loop keeps the time, so the figure starts late and the repeats keep their spacing |
| Feedback | How much of the line is written back into itself |
| Damping | How much the repeats lose at the top each lap |
| Diffusion | How much each lap is smeared on its way round |

There is no cross-feed. It only moves the output when the two sides carry different signals, and these two sides are one line read four times: measured dead everywhere but Stereo → Stereo below full Spread, and the one preset that set it sat at full Spread (`../README.md`). The [Dual Delay](../delay/README.md) keeps its own, as a pair, because its two sides really are two lines.

## The grid

Four taps, six controls each. **Level is the on switch**: the grid runs as far as the last tap whose Level or Send is above zero, and a silent tap keeps its settings rather than losing them. There is no Count, because a count and four levels are two ways of saying one thing and they could disagree (`../README.md`).

The line and the grid are one box of two rows, in columns: what the engine has one of, Spread among them, over what each tap has its own of. Each control in the lower row is one cell of four dials, a dial a tap, lit by that tap's own voice (`../../editor/README.md`). Every Level dial turns whatever the engine is reading, Level being how a tap is brought in; the dials of a tap past the count are faded and will not move.

Above the Tap cell is a unit toggle. It switches that cell's four dials between multiples of the base time and milliseconds, and it is a view select only: it is not a parameter and the host never sees it.

| Control | What it is |
| --- | --- |
| Tap | Where this tap reads, as a signed multiple of the time added to the base read. **Negative is earlier on the same line** |
| Level | How loud it is heard |
| Pan | Where it sits, once Spread is up |
| Send | How much of it is written back into the loop as well as to the output |
| Depth | Its share of the sweep depth. One is the depth the line was given |
| Phase | Where it reads the shared oscillator, in turns |

**Spread** is the axis between the two readings of a tap: at zero every tap is heard where its own line is, so the Pan dials do nothing; at one each tap sits where its Pan says. A tap layout with Spread at zero is a rhythm with no image, which is a real thing to want and also the most common way to wonder why the panning is not working.

Negative spacings are what make the PCM70 figure reachable: the loop is the whole cluster rather than its first step, so the base read goes at the *end* of the pattern and the earlier arrivals are shorter reads on the same line (`dsp-core/src/primitives/multitap/README.md`). `Circular Delays` is that layout, and its three arrivals land on one line with the first trimmed.

`Circulating` is the other half of the same idea and the figure the Lab used to reach through an eight-line ring: four taps around the field, **every one of them feeding the loop**, so what goes round is a different mixture on each pass and is re-placed rather than decaying where it is. `dsp-core/src/instrument/README.md` is why it lives here and not in the core's list.

`Scanner` is `Circular Delays` on a beat: a half note locked to the host, with the base read at the end of it on the right and three earlier reads at the first three eighths, hard left, a third left and a third right. Only the base read feeds the loop, so each lap starts again on the left an eighth after the last one ended on the right, and the figure scans across the field in the same order every pass.

**Send** is a share of the feedback rather than an addition to it, so a tap that feeds the loop cannot push it past where the Feedback control already put it. Raising sends makes each lap arrive at more places than the last without making it louder.

The line is allocated for the furthest read the grid can ask for, the time, plus a whole time of offset, plus three times of spacing, plus the sweep. The delay clamps a read it cannot serve rather than failing, so getting this wrong is silent: the last tap would collapse onto the end of the line and sound like a tap that had stopped moving.

## The medium

Damping and Character sit together for the reason the Dual Delay gives: they are the two halves of what dulls a repeat, and `CharacterSpine` already takes the damping cutoff as an argument and scales it. Character at zero reads `Clean`. **In Loop** places the blocks inside the feedback path, so each lap is worked on again.

**Diffusion** is in the same box and is not about dulling: four allpasses in the feedback path, so each lap is smeared again and the cluster softens into a wash as it circulates. `Circular Delays` is the preset that earns it, the PCM70 writing calling diffusion the thing that layout is known for. The arrivals keep their places with it running, because they are taps read from the line while the diffusers are in the loop, and the loop-length correction in `dsp-core/src/effects/stereo_delay/README.md` is what keeps those two independent.

## The sweep

One oscillator, read by every tap at its own phase and scaled by its own depth. Depth in milliseconds, rate in hertz, and four controls over the shape: axis, skew, bias and jitter. There is no stereo phase: the two sides read one line at one time, so an offset between them would be a relationship the grid has not been told about, the Phase row is where that is said.

The display draws one trace a tap, as deviation from the base time, which is how a layout with three depths looks like three voices rather than one.

## Output

Post high-pass and post low-pass on the wet path, a dry/wet mix, and Out Gain. Out Gain is the one control no preset writes.

## The Mono Delay's presets are on this menu too

After this plugin's own, under a heading that names their home, and the Mega and the Lab offer them in turn. One line read once is the grid at its degenerate case, the base read alone with Spread at zero, so this panel plays every one of them exactly as the Mono Delay does: `every_mono_preset_plays_the_same_in_the_multitap` loads each into both real plugins and requires the outputs to agree to the bit (ADR-0077). That holds because the two Time controls are one range, `params::taps::time_range`; the Mono Delay gave up its two seconds for it.

Five of them, Slapback, Tape Echo, Bucket Brigade, Lo-Fi Digital and Dotted 8th, used to be copied into this list as well, figure for figure. A sound has one home, and those are one line read once, so they live on the Mono Delay and are offered here.
