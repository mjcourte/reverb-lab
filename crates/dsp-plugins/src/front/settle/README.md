# Claude

# Settle

A resonance suppressor: the detector in `dsp-core/src/dynamics/resonance` decides where the material rings, and a bell cascade on an ERB grid takes those bands down while they ring. Four controls, because the detector needs no telling what to look for and the cascade needs no telling where to sit.

## Signal path

```text
 in L/R ─┬─► detector, on L+R ─► which bands ring ─► Suppressor: a depth a bell, inside Low…High, from Amount and Speed
         │                                                    │
         ├──────────────────────────────────────► bell cascade on an ERB grid, one cut for both sides ─► wet ─┐
         │                                                                                                    ├─► Delta? ─► × Out Gain ─► out
         └────────────────────────────────────────────────────────────────────────────────────────── dry ─────┘   off: wet
                                                                                                                  on:  dry − wet
```

- **Heard, then decided, then cut**, a block at a time: the detector hears the block before the bells that act on it are set.
- **The cut is causal and adds no latency**, which is why `dry − wet` is exactly what the bells took away and Delta is that and nothing smeared.

## Why the panel is this small

Every figure the suppressor runs on is derived. The bell centres come from the ERB law, each bell's Q from the bandwidth it is responsible for, and the floor under its attack and release from its own ring time, so a dial over any of them would be a dial over an answer the core already has. What is left is genuinely a player's: which part of the spectrum to look at, and how hard to act.

**Band, Low and High**, are the suppressor's own bounds and not the detector's `focus_hz`. The focus band is a hard edge on the flag, so a bell inside it would take full cut and its neighbour none, and sweeping the dial would step the sound. These bounds carry a raised cosine shoulder one bell wide instead, which is what `moving_a_bound_across_a_resonance_opens_the_cut_without_a_step` holds the code to.

The two dials are independent, so Low can be put above High. That is an empty band and the plugin does nothing: every bell falls outside one bound or the other, every weight clamps to zero, and the cascade is skipped. Swapping the bounds behind the player's back, or cutting on both skirts at once, would each answer the gesture with something nobody asked for.

**Amount** opens depth and shortens the time constants together, from nothing at all to the depth ceiling, which is set so that the whole sweep is worth turning rather than so that the top of it is unusable. Zero is a hard bypass rather than a run of flat bells: a unity bell is pass-through in the design equations and still accumulates rounding, worst where the poles crowd DC, which `a_flat_bell_leaves_a_rounding_floor_that_does_not_grow` measures. **Speed** is a trim over the top, neutral at centre, scaling both times and touching depth not at all. It reads as the factor it multiplies by, so `0.25x` is four times faster, and it cannot push either time below the band's own ring time whatever it asks for.

## The dials say what they take away

**High is lit from the top.** Both bounds then draw the part of the spectrum they remove: Low the skirt below it, High the skirt above. Lit from the low end, as every other unsigned dial in the suite is, High would be drawing what it *keeps* while the dial beside it drew what it *drops*, and the pair would read as two different quantities under the same caption. `KnobCell::from_top` exists for that, and `a_dial_lit_from_the_top_is_dark_at_its_maximum` pins the mirror.

## Delta

**Delta** plays `dry - wet`, which is what the bells take away, so a player can hear whether what is being cut is the ring or the note. That difference is exact only because the cut is causal and has no latency: inside a block the cascade is fixed, so `dry - wet` is `(1 - H) x` sample for sample, and a wet path that ran late would make it a comb instead. `delta_and_output_sum_to_the_input` holds the code to that, and at Amount zero the bypass makes the residue true silence.

It is a parameter, so a host can automate it, but no preset writes it, because a preset that played only the residue would sound broken. The switch crosses over on the gain ramp, because flipping between two signals in one sample clicks. It changes nothing the suppressor does, so the bars read the same either way.

## Reduction

One bar a band, hanging from the top, on a log frequency axis with the acting band shaded behind. The strip runs from the depth ceiling to zero, so it is full scale exactly when the dial is. The suppressor's whole claim is that it moves a few bands and leaves the rest, so a single reduction figure would be the average of exactly the thing the plugin exists to avoid doing: forty bells, one of them cutting hard, reads as a gentle shelf. The strip is a prototype for the spectrum display that belongs here, which is filed as mjcourte/reverb-lab#137.

**Balance** sits on the output, beside the one knob that cannot move it. Detection is on the mono sum and the cut is linked, for the gate's reason: one channel cut and not the other lurches the image. So a reading off centre here is the material's asymmetry, never the suppressor's.
