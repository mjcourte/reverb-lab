# dsp-measure

The crate that turns "it sounds about right" into a number. Capture the impulse response,
integrate it, and check the T60 you measure against the T60 you asked for, per octave band
and never broadband (ADR-0023). A reverb whose measured decay does not track its own
parameter has a bug, however nice it sounds.

This is a tool, not a library anything ships. It depends on `dsp-core` and on nothing in the
plugin, which is what lets it drive the instrument the way a host would rather than the way
the editor does.

## The default run, and what it prints

```powershell
cargo run --release -p dsp-measure -- --t60 2.0 --damping 6000
```

Captures the impulse response, runs Schroeder backward integration, and fits T60 per octave band
against the requested value. Writes `out/ir.wav` and `out/edc.csv`.

**The bands are the measurement; broadband is not a decay time.** A damped tail is a sum of bands
decaying at different rates, so its curve bends and a single fitted exponential depends on how
much spectrum there is to integrate, which makes it a function of the sample rate. It stays
printed below the table, with that caveat, because it is still valid for comparing two settings at
one rate (ADR-0023).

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

## The layout separates figures from the instrument they are taken from

| Module | Holds | Knows about |
| --- | --- | --- |
| `analysis/` | `decay`, `density`, `spectrum`, `stereo`, `brightness` | buffers and nothing else |
| `ir` | `Ir`, `capture_ir`, `capture_noise`, `write_wav` | the `Reverb` trait, and `Engine` for noise |
| `instrument` | `preset`, `engine_for`, `width_of`, `without_a_carrier` | presets, `Settings`, the chain |

Everything in `analysis/` would serve a different reverb unchanged: it takes buffers and
returns figures, and none of it knows what produced the signal. That is what lets one decay
figure be quoted for a bare delay line, for the assembled instrument, or for a WAV somebody
else recorded. `instrument` is the part that would not transfer, and a bin measuring a
component reaches straight past it.

`SAMPLE_RATE` is at the crate root because every bin needs it and the point of it is that
they share one, not which one it is. The engine recipe — `BLOCK`, `MAX_DELAY_SECS`,
`MAX_PREDELAY_SECS` — sits in `instrument` beside `engine_for`, which is the only reason
those three figures exist. The last two are allocation ceilings rather than settings.

## The bins are the crate

`src/bin/` is thirty-six single-purpose measurements and about eight times the lib's size.
That ratio is right: the lib holds what more than one question needs, and a question is a
bin. They stay flat in one directory because cargo only discovers `src/bin/*.rs`, so grouping
them into folders would cost a `[[bin]]` stanza each and a silent miss the first time one was
forgotten. Each bin's header says what it asks and why, which is where the grouping lives.

Always run them `--release`. Debug-build DSP measurement is unusably slow, and output goes to
`out/`, which is gitignored.

A bin asserts nothing by default. It prints a table and the reader draws the conclusion;
tests here cover the measurement functions, not the measurements. Where a bin did carry a
test, the thing under test turned out to belong in the lib, and it moved there.
