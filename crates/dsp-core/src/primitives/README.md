# primitives

The building blocks, none of which knows what it is part of: a delay line, the three allpass forms in `allpass/`, a filter, an envelope follower, an LFO, the weighted level in `loudness`, the tap bank in `multitap/`, and the analysis bins in `bank`. Everything else in the crate is assembled from these, so a change here is felt in every module above it.

Two of them have design arguments of their own and carry their own READMEs. The rest are textbook forms, and what is worth writing down about them is the form itself.

`bank` is a third kind: textbook filters, but arranged by a law that is a decision rather than a form. Its centres, its frequency-dependent Q and the floor on its integration time are set out where they were chosen for, in `../dynamics/resonance/README.md`, because the bank exists for that detector and a second copy of the reasoning here would be the thing this page is against.

## The mathematics

### The one-pole filter, and what a first-order slope buys

```text
    y[n] = y[n-1] + a (x[n] - y[n-1]),    a = 1 - exp(-2 pi fc / fs)
```

One state, 6 dB an octave, and the corner is where the magnitude is 3 dB down. The exponential coefficient is the exact pole placement rather than the `2 pi fc / fs` approximation, which matters because these sit at a few kHz against a 48 kHz rate and at corners near Nyquist the two diverge.

A first-order slope is gentle enough that a shelf built from it moves a band two or three octaves wide, which is a decision rather than a shortcoming where the thing being shaped is a decay (`../controls/README.md`).

### The envelope follower is one pole with two coefficients

```text
    a = exp(-1 / (tau * fs))
```

Attack and release are the same recurrence with different `tau`, chosen by whether the input is above the current level. `tau` is the time to reach `1 - 1/e` of a step, not the time to arrive, so a follower quoted at 10 ms is most of the way there at 30. The detector is what a compressor, a gate, a ducker and a swell all share (`../dynamics/README.md`).

### A delay line is a circular buffer with a read either side of the write

`tap(0)` is the slot about to be overwritten, which is why the fractional reads are valid only from two samples up, and why nothing may reach for a shorter delay than that (`allpass/README.md`). A write followed by a read of `d` samples is a delay of `d`; a read followed by a write is a delay of `d + 1`, and the two differ by the one sample that makes a feedback loop's length ambiguous if the order is left unstated.

### Cubic interpolation, because linear's fractional-delay filter sweeps the top end

Linear interpolation's fractional-delay filter is `(1-f) + f*z^-1`, whose gain at Nyquist is `1-2f`: unity at `f = 0` and a complete null at `f = 0.5`. Sweeping the fraction therefore sweeps the high end in and out, which on a modulated tap is a level pump locked to the LFO rather than a pitch movement. The 4-point Catmull-Rom kernel loses 0.8 % at 6 kHz against linear's 7.6 %, and a test asserts the RMS error is at least 3x better. That is the reason a modulated read is cubic here and not the cheaper thing.

### The LFO is a phase accumulator

Phase advances by `rate / fs` a sample and wraps at one, so the shapes are functions of a number in `0..1` and a shape change cannot move the phase. Jitter perturbs the *timing* rather than the waveform, which is why a shape or a skew still comes round the same every cycle and only jitter makes one cycle differ from the next.

### Skew is one control over the shapes that exist, and the asymmetry survives the interpolator

The analogue choruses worth copying are "asymmetric sine-ish", a sine rising and falling at different rates because the circuit charging the sweep is not the circuit discharging it. That is one parameter over the existing sine rather than a longer enum, and zero is exactly the shape `LfoShape` names. Measured at 1.5 ms and 0.8 Hz (`--bin lfo`):

```text
  shape        skew   peak at       up     down    sharp    flat
  Sine         -0.9     0.353   +23.50    -9.57     28.0    13.5
  Sine         +0.0     0.250   +13.03   -13.16     16.0    16.0
  Sine         +0.9     0.147    +9.51   -23.86     13.0    28.5
```

Up and down are the extremes of detune the sweep itself produces; sharp and flat are how far a played 440 Hz tone's energy actually reaches each side of the carrier. At full skew one side of the line reaches twice as far as the other, which answers the question that made this worth measuring rather than assuming (R78): at chorus depths the asymmetry is not lost in the interpolator's noise floor.

### The oscillator is ramped across the block, not held

It is evaluated at block edges and linearly interpolated across the block. Holding it per block steps the read pointer by a fraction of a sample every block, which is inaudible in a slow tail and an audible stair in a flanger sweep.

### A clock-swept delay is a reciprocal, and its asymmetry is in position alone

A bucket brigade has no read pointer, only a clock, and its delay is `tau = N / 2 f_clock`. A clock swept symmetrically to `f(1 - delta m)` therefore gives `tau / (1 - delta m)`, which reaches further out than in: that is the whole difference between a digital chorus and a bucket-brigade one, and it is why `delta` is a depth as a fraction of the base time rather than a time.

The asymmetry stops at position. Differentiating, `d tau / dt` carries a factor `1/(1 - delta m)^2` which is indeed larger on the long side, but peak pitch deviation happens where `dm/dt` is largest, at `m = 0`, and both crossings of zero see that factor at one. So the mapping moves how far the sweep reaches and leaves the peak deviation where it was, and a bucket brigade's lopsided *pitch* comes from the LFO's own rise-and-fall asymmetry instead (`DEAD-ENDS.md`). At the same nominal depth the long side reaches much further, so the mapping is a depth effect rather than a shape one (`dsp-measure` `--bin bbd`).

### The A-weighting curve is three biquads, and its gain is derived rather than written down

```text
    A(s) = k s^4 / [(s + w1)^2 (s + w2) (s + w3) (s + w4)^2]
```

Six poles and four zeros, from IEC 61672: double poles at 20.60 Hz and 12.19 kHz, single poles at 107.65 Hz and 737.86 Hz, every zero at DC. That falls out as three sections of the two forms already here. The double poles are a second-order high-pass apiece at `Q = 0.5`, which is exactly `s^2 / (s + w)^2`, pole pair and zero pair in one. The two single poles are one low-pass, because `(s + w2)(s + w3) = s^2 + (w2 + w3) s + w2 w3` is the biquad form with `w0` their geometric mean and `Q = w0 / (w2 + w3)`.

**Not two one-poles.** `OnePoleLp` is impulse invariant, so its response flattens towards Nyquist where the curve is still meant to be falling, and the pair of them puts 8 kHz about 3 dB high at 48 kHz against 0.65 dB for the biquad (`dsp-measure` `--bin weighting`). The one-pole is the right damping element in a loop and the wrong section for a curve that has to match a published table.

`k` is whatever makes the cascade unity at 1 kHz, and it is computed at construction from `Biquad::magnitude_at` rather than carried as a literal, because the bilinear transform places the sections at the sample rate: a constant fitted at 48 kHz is wrong at 96. That evaluation runs in double precision even though the coefficients are single, since a section cornering far below Nyquist has `a1` near -2 and `a2` near 1 and single-precision cancellation there loses most of the answer at the bottom of the band.

What is left is the warp, which the bin tabulates: the error is inside 0.2 dB up to a couple of kilohertz at every rate, and above that it grows with how close 12.19 kHz sits to Nyquist, worst at 44.1 kHz.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.
