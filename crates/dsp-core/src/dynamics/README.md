# dynamics

Gain moved by an envelope follower, and the judgement that moves one: the gate, the output
limiter, the compressor, the duck-and-swell pair in `follower`, and the resonance
suppressor in `resonance/`. All of them ask `primitives::envelope` the same question and
differ in what they do with the answer, which is why they sit together rather than beside
the stage each one acts on.

`resonance/` is the odd one and carries its own record. It asks that question of a whole
spectrum at once, through the bin bank in `../primitives/bank.rs`, and answers it per band
rather than for the signal: a detector naming the bands that ring and a cascade of bells
pulling them down, which is the only thing here that moves a different gain at every
frequency.

Two themes run through everything here. A time knob is a **one-pole time constant**, not a 10-90 % figure. And a detector reads the **dry or the input**, never the wet.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### A time constant is not a 10-90 % time, and the factor is exactly ln 9

```text
    a = exp(-1 / (tau * fs)),    y[n] = y[n-1] + (1 - a) (x[n] - y[n-1])
```

`tau` is the time to reach `1 - 1/e` of a step, about 63 %. A one-pole step crosses 10 % at `tau ln(10/9)` and 90 % at `tau ln 10`, so the interval between them is

```text
    tau * ln 9 = 2.197 tau
```

which is why a knob here reads 2.2x smaller than the same control on a data sheet quoting a rise time. `--bin gate` measures 2.20 to 2.29x across three orders of magnitude, and the residual above 2.197 is the detector's own fall. Hold overshoots by a constant 19.5 ms for the same reason: it is the detector relaxing, not a scaling error.

### What one ratio knob covers

Below the threshold the gain in decibels is

```text
    reduction = clamp((threshold_db - key_db) * (ratio - 1), 0, range_db)
```

At `ratio = 1` the first factor vanishes and the block is a wire; by 8:1 the curve reaches the range floor within a few decibels of the threshold, so the knob already spans expansion through gating and a mode switch would only name regions of it.

Ducking is the same shape read upward, and simpler, because the amount is also the span:

```text
    reduction = min(key_db - threshold_db, amount_db)
```

So full depth arrives exactly when the input is Amount above Threshold, which is a sentence that fits in hover text and needs no ratio control to finish it. Swell cannot borrow that trick: its amount is a proportion of the decay rather than a distance in decibels, so its span over the threshold is a fixed constant.

### A bound with no lookahead is an identity, not an estimate

```text
    g = min(1, ceiling / |x|)
```

computed from the very sample it multiplies, so `|y| <= ceiling` holds identically at every sample and every input. That exactness is the only property insurance is asked for, and it is what a lookahead buffer trades away in exchange for transparency and reported latency.

The price is in the same expression. With `g` following `|x|` rather than its envelope, a sustained overload is distorted rather than ducked, because the gain is now a function of the waveform. That is paid only by settings already past full scale.

### Why a peak follower needs a release floor

The detector rectifies, so its input is at twice the key's frequency. A release shorter than half a cycle of the lowest key content lets the envelope track the rectified waveform instead of its level, and a gain following a waveform is distortion. `MIN_RELEASE_MS` is that floor.

## References

- Giannoulis, Massberg and Reiss, "Digital Dynamic Range Compressor Design: A Tutorial and Analysis", JAES, 2012. Detector placement, and the smoothing forms.
- Zölzer, *DAFX: Digital Audio Effects*. The gate and limiter structures.

## Decisions

### One ratio knob for gate and expander, across the wet output

A gated-reverb sound needs a gate across the wet output, and that is the one place this one acts: the last stage of the wet path before the blend with the dry. Hardware splits gate and expander with a mode switch. Here it is one block with a `ratio` parameter and no switch of either kind.

The ratio subsumes the hardware mode switch, by the arithmetic above, and it is the gate's on and off as well: 1:1 is a wire, so a gate nobody has set up is a gate that is not in circuit. `GateSettings::default` and the Gate Ratio parameter both start there, which is why the other five defaults can be the ones a working gate wants. Hysteresis is fixed at 3 dB and detection always linked, because the alternatives have no use: unlinked detection makes the image lurch and no hysteresis chatters.

It is keyed from the dry signal, so the tail is chopped rather than merely shortened, and the dry path the listener hears is untouched.

### The output limiter guarantees a ceiling rather than sounding good

Nothing bounded the output. Output Gain is a plain multiply with 12 dB of range above unity,
Character's saturator sits inside the feedback loop where it can be driven by feedback rather
than by input level, and Freeze deliberately bypasses the loop's losses. Each is a reasonable
control on its own and the combination can leave the plugin well past full scale, which is not
a setting anyone chose.

A limiter whose threshold sits below its ceiling is a compressor doing a limiter's job and is heard on everything; one whose only level is the ceiling does nothing until the output would have clipped. The two want different defaults, control sets and names. **This is the second kind**: insurance, so one control, no bypass, and no threshold distinct from the ceiling.

No bypass, because a ceiling at 0 dBFS already is one: the only sample it touches there is one that would have clipped, and a switch to turn off protection against clipping is a switch to choose clipping. `MAX_CEILING_DB` is 0 and the parameter cannot be set above it. `the_output_never_exceeds_the_ceiling` checks the bound against input fifty times over the ceiling at four settings.

The distortion on a sustained overload is stated in the module header and in the hover text rather than hidden, because it is the price of an exact bound. Release is fixed at `RELEASE_MS` rather than exposed, a control there being a way to choose between two bad outcomes: fast enough to distort a sustained overload, or slow enough that one loud sample ducks the next syllable. The detector is the stereo pair's peak and the gain shared, because a limiter that pans the mix on transients is worse than one that is heard.

A lookahead buffer would buy transparency at the price of reported latency on a plugin that has none. That is a separate decision with a user-visible cost, open rather than closed.

### Ducking keys on the input and has no attack control

The complaint was that the larger reverbs take over. The available fix was to turn the reverb
down, which buys the next phrase back by giving up the tail that was the reason for the
setting.

**The key is the input**, which the gate already does for the same reason, so the ducker follows a precedent rather than setting one. Reading the input rather than the dry *output* matters at a mix of 100 %, on a send: there is no dry to be heard there, but there is still a source.

Three controls, and the law above makes them describe each other, so Amount of zero is off and there is no separate bypass. Release is the only time control and the musical one: short and the reverb blooms between words, long and it stays down across a phrase.

The ducker runs last on the wet, after the post tone, so what steps back is the whole wet path rather than the reverb alone. The complaint is about what the wet does to the next phrase, and a delay repeat crowds a vocal exactly as a tail does.

### Swell is the same detector as ducking, with a second destination

One follower, one threshold and one release, with two outputs: a gain on the wet, and a scale on the decay. They are genuinely two effects, ducking moving the level and leaving the tail alone while swell does the reverse, but they ask the input the same question, and asking it twice would mean two thresholds and two releases for one judgement about when the source is playing.

`ducking_moves_level_without_the_decay_and_swell_the_reverse` is what keeps the two separable. Without it, folding either law into the other would pass every other test in the module, because each of those sets one control and leaves the other at zero.

Swell is set per block, like matrix modulation, because `set_t60` recomputes every line's gain and a swell is orders of magnitude slower than a block. The decay scale is floored at `MIN_DECAY_SCALE`, because a decay of zero is not a reverb with a short tail: the network stops ringing and the swell has nothing to open out into.

Threshold and Release are shared, so the two effects recover together. Splitting the release is the cheap half if play-testing wants them apart, and the detector would still be shared; nothing here is built on them being one number.

### The bypass stops at the gain, so a bypassed detector still hears

`Gate::process_sample` and `Dynamics::process_sample` follow their key before they decide whether they are in circuit, and only the gain is skipped. Both ship at their bypass, Ratio 1:1 and Amount 0 dB, so the state a player meets first is the one in which the key is most worth reading: a threshold is set by watching the key against it, and a detector that returned early would leave the panel's bars dead until the device was already engaged.

The output is untouched either way, which `the_key_still_reads_while_the_gate_is_bypassed` pins by asserting equality on every sample it feeds, and `a_ratio_of_one_passes_everything_untouched` already did. What it costs is one `abs`, one compare and a multiply-add per sample on an instance using neither device. `--bin gate` prints every figure it printed before, to the digit, which is what says the change reached the gain path and nothing else.

The open and hold state is left where it stood while the ratio is down. There is nothing to hold open, and a gate that spent the bypass counting a hold would arrive at its first engaged sample mid-count.

