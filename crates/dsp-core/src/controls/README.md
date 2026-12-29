# controls

The control macros: one axis each, driving several settings through staged knees. `density.rs` walks the network from a delay to a wash, `tone.rs` sets the decay's colour, `character/` carries a flavour and an amount with its own README beside it, and `delay.rs` is the same idea applied to the stereo delay rather than the network. `tail_loop.rs` and `voices.rs` are loops rather than knobs: the Cascade's and the Voicing's per-stride glue between a detector, the partials it follows and the voices sounding them, which each plugin and the engine's Late stage play through one copy.

This is the only tier allowed to reach sideways into several components at once, which is the whole point of it. There is deliberately no `Macro` trait: what they share is testing, and that lives in the test-only `checks` module.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### Why a darker tail fluctuates more

The envelope of a narrowband noise process is Rayleigh distributed, and a window of duration `T` holding a band of width `B` carries about `BT` independent samples, so the relative spread of the envelope measured over that window goes as

```text
    sigma / mean  ~  1 / sqrt(B T)
```

Damping **inside** the feedback loop shortens the high-frequency decay, so what is still sounding a second later occupies a narrower band than what started. Halving `B` raises the fluctuation by root two at the same window, and that fluctuation is what the ear calls throb. Heavy in-loop damping is not a way of making a tail dark; it is the mechanism by which a tail comes to throb.

Outside the loop nothing of the sort happens. A post filter is a fixed transfer function applied once, so it changes the timbre and leaves the decaying band as wide as it was: with per-pass gain `g` and filter response `a(f)`, an in-loop filter gives

```text
    T60(f) = -3 ln(10) * tau_loop / ln(g a(f))
```

a decay time that is a function of frequency, where a post filter leaves `T60(f)` exactly as the loop set it. That is why darkness is two controls rather than one, and why the dark end of the tone axis looks timid for a control named for darkness.

### Where a first-order shelf actually delivers its gain

A first-order shelf approaches its far asymptote as `1/f`, so the transition spans several octaves either side of the crossover rather than turning over at it. A point 1.7 octaves below a 400 Hz crossover is therefore **inside** the knee, not below it, and reads part of the requested gain: the shortfall is the near field of the transition rather than a limit on the amount. Raising the crossover moves the same point further out and the stated multiplier arrives.

So the two controls are coupled, and what a first-order shelf costs is the sharpness of the boundary, never the depth.

### Why the shelf in the loop may not be resonant

The shelf sits inside the feedback loop, where `set_bass_multiply`'s guarantee is one line: total low-frequency loop gain is `g^(1/m)`, which is below unity for any positive `m` whenever `g` is. The argument holds because the shelf's gain is bounded and monotonic. A second-order shelf with any resonance near the knee puts the loop gain above the calibrated per-pass value in a narrow band, which is exactly what the calibration protects. **A filter in the loop is not free to have whatever response is convenient**, which is the same constraint as the damping floor.

## References

- Schroeder, "Natural Sounding Artificial Reverberation", JAES, 1962. The statistics of a reverberant tail, and the Rayleigh envelope.
- Schroeder, "New Method of Measuring Reverberation Time", JASA, 1965. Backward integration, which is what every decay figure here is read from.
- Jot and Chaigne, "Digital Delay Networks for Designing Artificial Reverberators", AES, 1991. Per-band decay as a filter in the loop.

## Decisions

### Drive six structural settings from one density control, staged not parallel

The network has six structural controls, line count, scatter, per-line diffusion, input diffusion, pan spread and modulation depth, plus per-line overrides. Exposed individually that is roughly 400 values, and they are not independent in any useful way: the settings that sound good form a one-dimensional curve. One `density` control is the arc length along it.

**The curves are staged, not parallel, and the staging is the reason this is a module rather than six `lerp` calls.** Scatter opens first, because it is the actual delay-to-reverb axis: it turns independent taps into a network. Per-line diffusion follows, since smearing a still-isolated tap only makes one blurry echo. Input diffusion comes last of the three because it costs transient definition, which a listener notices first and forgives least. Modulation arrives only once the tail is dense enough for pitch movement to read as shimmer rather than wobble. Ramping everything together gives a half-scattered, half-diffuse mush in the middle that is neither a delay nor a reverb.

`Lines (Max)` is a CPU ceiling rather than a sound control, since the spine makes its whole journey within whatever ceiling is set. The clean end must stay genuinely clean: density 0.0 to 0.2 never reaches the mixing threshold, which is what makes it a delay rather than a thin reverb. `--density-sweep` prints the staging and is what the header diagram is drawn from.

The ordering has since become load-bearing for a second reason nobody intended. `scatter_leads_diffusion_all_the_way_along` is what keeps the decay calibration's spread from being user-visible (`../fdn/README.md`), so weakening the guard on this record's reasoning alone would reopen a fault in a different control.

### Keep in-loop damping above 7 kHz so the tail does not throb

Certain dark presets were reported as throbbing. Loop damping, bass multiply and its crossover are not independent in practice and answer one question between them: does the tail darken, and does the bottom hang over. So there is one tone axis, warm at 0 to even at 1, fitted through what the presets already asked for so the landmarks keep their character, and loop damping stops at 7 kHz.

The mechanism is in the mathematics above, and it is why plain brightness is the post low-pass's job instead: darkness taken outside the loop costs nothing. Two different things, which is why they stay two controls.

Every leg is geometric, because all three quantities are ratios: a factor matters, an offset does not. `--bin throb` measures envelope fluctuation against in-loop damping and post-filter cutoff, and taking darkness outside the loop measures strictly better on both axes: 2500 Hz in-loop alone reads 18.4 % throb at an HF share of 0.717, while 9000 in-loop with a 2200 post filter reads 13.4 % at 0.509, darker *and* smoother.

### Two trims reach the decays the tone axis cannot

Tone lengthens one end as it shortens the other, so a tail short at both ends is off the axis, and that is the decay a hardware cloud has: about 7 s at 125 Hz, 12 at 1 kHz and 5 at 4 kHz (`../../../../docs/experiments/cloud-reverb/`). Low Decay is a factor on the bass multiply and High Decay one on the damping cutoff. Both rest at 1.0, where the macro is untouched.

**High Decay goes under the 7 kHz floor, on purpose.** The floor above stands for Tone, which never crosses it. Fitting the hardware's decay with the floor kept leaves 10 % of error against 5 % without it, and throb rises from 8.4 % to 9.3 %. The hardware reads 9.2 %, so here the throb is part of the sound being matched. The cost is stated in the control's help, and plain darkness is still the post low-pass's job.

**Two trims and not three free controls.** The crossover stays on Tone: freeing it as well moves the fit from 5 % to 4 %.

### The region space's third axis is effective brightness, not in-loop damping

Moving darkness out of the loop took Hall from 4 kHz of loop damping to a 6 kHz post filter and Cathedral to mild loop damping with a 2.2 kHz post filter, with measured throb falling from 17.0 % to 12.1 % at equal or greater darkness. **The region table did not follow.** Its third axis was the in-loop damping cutoff and the two centres kept their pre-migration figures, which the 7-18 kHz tone macro cannot express.

Seven of the nine landmarks were reachable. Hall's closest approach was 1.009 and Cathedral's 1.857 where containment needs 1.0 or less, and both misses were *entirely* the damping term: `log2(7000/4000)/0.8` is 1.0092 and `log2(7000/2500)/0.8` is 1.8568, matching to four decimals. The density and size centres were already exactly reachable, so the row and the map could never name two of the nine landmarks, and the two presets sat outside the regions they are named for.

So the axis is **effective brightness**, the lower of the in-loop damping cutoff and the post low-pass, because the darker filter decides what is still audible. `Coord::new` takes both and does the `min`. The centres do not move: in-loop spans 7-18 kHz and the post filter 1-20 kHz, so effective brightness spans 1-18 kHz and every centre is inside it. With the presets exactly as they ship, Hall lands at 0.731 and Cathedral at 0.231. `Region::apply_to` returns the post low-pass the caller must apply, and is `#[must_use]`, because an `Fdn` cannot hold a region's brightness by itself.

The falsifiability check had to learn brightness, since it compares echo density and mixing time and both are blind to a post filter: with the dark end outside the loop, Hall and Cathedral measured as one region with two names. The measure it gained, `hf_share`, is confounded, a tail's spectrum coming from the network as much as from the filters, so it is not monotonic in cutoff, Slapback at 8 kHz reading 0.619 against Plex at 6 kHz reading 0.689. It is only ever asked to separate pairs already alike in density and timing. Its threshold is load-bearing: Hall and Cathedral differ by 0.076 against a 0.05 limit, so at the 0.08 used for the density axes they would merge.

**What was missing all along was a reachability test.** `--regions` checked that the landmarks measure differently from one another, which says nothing about whether you can get to one. `every_region_is_reachable_with_the_controls` sweeps the controls and asserts every landmark is inside their reach.

### The bass shelf stays first order

Measured at a 2 s request with 6 kHz damping, the achieved multiplier at 125 Hz against a 2.011 s baseline:

| requested | crossover 400 Hz | crossover 1600 Hz |
|---|---|---|
| 0.25x | 0.375x | 0.284x |
| 2.0x | 1.807x | 1.964x |
| 4.0x | 3.197x | 3.858x |

The gradient is not a ceiling on the amount, for the reason in the mathematics above: raise the crossover and the stated multiplier arrives, 1.96 of a requested 2.0 and 3.86 of 4.0.

Nothing shows the figure to anyone. Low Decay is a percentage of what Tone asks for and the crossover has no control, so the multiplier is tuned against the resulting tail rather than against its own nominal value. Along Tone alone the warm end asks 1.8x at 240 Hz and delivers 1.52x at 125 Hz, and the even end asks 0.9x at 450 Hz and delivers 0.900x, exact because a multiplier near unity needs almost no shelf gain and the gradient has nothing to erode.

A steeper shelf would risk the in-loop guarantee, which is the third part of the mathematics above. If a deeper low-frequency rise is ever wanted there are three octaves of unused range between the shipped 1.8x and the 4.0x clamp, plus the crossover, before the gradient becomes the binding constraint. Reach for those first; the filter order is the last thing to change, not the first.
