# dsp-measure

Impulse-response capture and analysis: take the response, integrate it, and check the T60 measured against the T60 asked for, per octave band and never broadband (ADR-0023). A reverb whose measured decay does not track its own parameter has a bug, however nice it sounds.

This is a tool, not a library anything ships. It depends on `dsp-core` and on nothing in the plugin, which is what lets it drive the instrument the way a host would rather than the way the editor does.

## The default run

```powershell
cargo run --release -p dsp-measure -- --t60 2.0 --damping 6000
```

Captures the impulse response, runs Schroeder backward integration, and fits T60 per octave band against the requested value. Writes `out/ir.wav` and `out/edc.csv`.

**The bands are the measurement; broadband is not a decay time.** A damped tail is a sum of bands decaying at different rates, so its curve bends and a single fitted exponential depends on how much spectrum there is to integrate, which makes it a function of the sample rate. It stays printed below the table, with that caveat, because it is still valid for comparing two settings at one rate (ADR-0023).

Reference output, 48 kHz, 16 lines, scatter 1.0, line diffusion 0.6, T60 3.0 s, damping 6 kHz:

```text
  total delay      1342.4 ms (Jot wants >= 450.0 ms for this T60)

  band        T60      vs req    r^2
    125 Hz   2.880 s    -4.0 %  0.9984
    250 Hz   3.004 s    +0.1 %  0.9986
    500 Hz   2.997 s    -0.1 %  0.9990
   1000 Hz   2.813 s    -6.2 %  0.9998
   2000 Hz   2.408 s   -19.7 %  0.9997
   4000 Hz   1.784 s   -40.5 %  0.9995
   8000 Hz   1.091 s   -63.6 %  0.9990

  broadband   2.598 s   -13.4 %  0.9974
  Not comparable across sample rates: one exponential fitted to bands that
  decay at different rates. The same request reads 10-20 % shorter at
  192 kHz than at 44.1 kHz, by an amount that depends on the request.
  Quote the bands.

decaying into silence, ns/sample:
  FTZ+DAZ on   231.05
  FTZ+DAZ off  349.38   (1.5x)
```

## The mathematics

Every figure here is taken off a buffer. What produced the buffer is the other crates' subject, and the engine's own arithmetic is `dsp-core`'s: `dsp-core/README.md` is the map.

### The energy decay curve, and the window fitted to it

Schroeder's backward integration is the squared response integrated from the tail toward the start,

```text
    EDC(t) = integral from t to infinity of h(tau)^2 dtau
```

normalised to 0 dB at `t = 0`. Reading the squared response directly gives a curve that fluctuates by more than the slope being measured; integrating backwards removes that fluctuation, which is what makes a straight-line fit mean anything.

The fit runs from −5 dB to −35 dB and is extrapolated to −60, which is ISO 3382's T30 convention. Starting below 0 dB skips the direct sound and the early reflections, and stopping at −35 dB stays above the noise or numerical floor. `r^2` is reported beside every figure because the fit is only a decay time while the curve it was fitted to is straight.

Bands are the seven ISO 3382 octave centres from 125 Hz to 8 kHz, each a fourth-order bandpass of two cascaded biquads applied forward only, as ISO 3382 prescribes: the filter's own ringing is far shorter than any tail worth measuring, so there is nothing for a zero-phase pass to buy.

### Echo density is a Gaussianness statistic, not a count

Count the samples in a window lying more than one standard deviation from the mean, divide by the window's length, then divide by the fraction a Gaussian signal would give,

```text
    erfc(1 / sqrt(2)) = 0.3173
```

A sparse set of echoes has most samples near zero and a few large ones, so the fraction is small; a diffuse wash looks Gaussian, so the ratio approaches 1. The constant is specifically Gaussian, and uniform noise sits at about 1.33 on the same scale rather than at 1.

Two consequences follow from the statistic rather than from the signal. It is scale-invariant, comparing a window against its own standard deviation, so a window holding nothing but a settling artefact still reports a density: that is what the validity floor exists to catch. And a 25 ms window either holds an echo or does not, so point samples of a sparse tail swing wildly, which is why a mean over a range is the figure to act on.

### A comb is a sinusoid in the log spectrum

A comb makes `log|H(f)|` periodic in `f` with period `1/tau`, so "is this a flange, and at what delay" is "how much of the log spectrum is one sinusoid". The projection onto a unit cosine at each candidate delay is normalised by what a unit cosine itself projects to over `N` bins,

```text
    sqrt(N / 2)
```

so a spectrum that is purely one comb scores 1 whatever its depth, and coherence and depth stay two figures. This is a cepstrum evaluated where the answer could be rather than everywhere: 0.2 ms to 40 ms, a flange at one end and a slapback at the other.

### Group delay without unwrapping

Group delay comes from the `n * h[n]` identity rather than from differentiating phase,

```text
    tau(w) = Re{ FFT(n * h[n]) / FFT(h[n]) }
```

which is the only reason it is tractable on a diffuse tail: the phase of a late field is essentially random, and an unwrapper cannot tell a real step from noise. A diffuse field reads as a flat mean with a large spread, energy arriving at all delays at every frequency about equally, and a dispersive one has the **mean** sloping.

### The two scalars a comparison reduces to

Stereo width is the energy in the difference against the energy in the sum, in dB, so zero is a pair of channels as far apart as they are alike and a mono signal floors at whatever the epsilon allows. Brightness is the share of tail energy above 1 kHz, between 0 and 1, which is one subtraction and two sums: enough to say whether two tails are equally dark, which is all it is asked.

Neither is an absolute. Both compare two captures of similar structure and say which is wider or darker.

## References

- Schroeder, "New Method of Measuring Reverberation Time", JASA, 1965. Backward integration, and the energy decay curve.
- ISO 3382-1, *Acoustics: Measurement of room acoustic parameters*. The octave centres, the T30 window, and forward-only band filtering.
- Abel and Huang, "A Simple, Robust Measure of Reverberation Echo Density", AES, 2006. The normalised echo-density statistic and its Gaussian constant.
- Oppenheim and Schafer, *Discrete-Time Signal Processing*. The `n * h[n]` group-delay identity, and the cepstrum the comb statistic restricts.
- Bristow-Johnson, *Cookbook formulae for audio EQ biquad filter coefficients*. The bandpass sections.

## Decisions

### The layout separates figures from the instrument they are taken from

| Module | Holds | Knows about |
| --- | --- | --- |
| `analysis/` | `decay`, `density`, `dispersion`, `spectrum`, `stereo`, `brightness`, `onset`, `ringing`, `throb`, `align` | only buffers |
| `ir` | `Ir`, `capture_ir`, `capture_noise`, `noise_burst`, `read_wav`, `write_wav` | the `StereoProcessor` trait, and `Engine` for noise |
| `plot` | `Axes`, `Plot` | pixels and hertz |
| `instrument` | `preset`, `engine_for`, `width_of`, `without_a_carrier`, `balance_db` | presets, `Settings`, the chain |

Everything in `analysis/` would serve a different reverb unchanged: it takes buffers and returns figures, and none of it knows what produced the signal. That is what lets one decay figure be quoted for a bare delay line, for the assembled instrument, or for a WAV somebody else recorded. `instrument` is the part that would not transfer, and a bin measuring a component reaches straight past it.

`SAMPLE_RATE` sits in `instrument` beside `engine_for`, which every bin pairs it with, and the point of it is that the bins share one rate, not which one it is. The engine recipe, `BLOCK` and `MAX_DELAY_SECS` and `MAX_PREDELAY_SECS`, sits there too, which is the only reason those three figures exist. The last two are allocation ceilings rather than settings.

### The bins are the crate

`src/bin/` is single-purpose measurements, and far more code than the lib. That ratio is right: the lib holds what more than one question needs, and a question is a bin. They stay flat in one directory because cargo discovers only `src/bin/*.rs`, so a folder would cost a `[[bin]]` stanza each and a silent miss the first time one was forgotten. Each bin's header says what it asks and why, which is where the grouping lives.

Always run them `--release`. Debug-build DSP measurement is unusably slow, and output goes to `out/`, which is gitignored.

A bin asserts nothing. It prints a table and the reader draws the conclusion; the tests here cover the measurement functions and not the measurements, so no bin holds one and `--lib` is the whole suite.

### A box that cannot be opened is read through its bypass

`--bin outboard` measures hardware from recordings, so the path to it is part of every take. A fully wet reverb smears whatever marker it is sent, so no marker inside the take can say when the input arrived. The bypassed box can, because what comes back is the test file with one delay and one gain, and the bin refuses a path that leaves more than that. A take read without it is lined up on its own first arrival, and its predelay is lost.

The same subtraction between two takes says more than comparing their figures does: two settings that null are one processor, where two that agree on decay and density may be anything.

### Some figures are pictures, and the pictures are SVG

A table answers "how much" and answers "where, across the spectrum, over several seconds" badly. `plot` draws the second kind: a curve against log frequency, and a heat map over time and frequency, which is what `--bin resonance --wav` and `--bin suppress --wav` need to be judged on real material at all.

SVG because it is text. A raster crate is a dependency and a decoder to trust, where this is markup that any browser opens and any diff reads, and the two plots wanted here are a few hundred lines. Nothing in `plot` is a charting library and nothing in it should grow into one.

The ramp is sampled from viridis, monotonic in lightness, so a cell's value survives being printed and reads the same to a colour-blind eye. The editor's Okabe-Ito palette is categorical and is the wrong tool for a quantity.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.
