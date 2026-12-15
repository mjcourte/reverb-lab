# dsp-measure

The crate that turns "it sounds about right" into a number. Capture the impulse response,
integrate it, and check the T60 you measure against the T60 you asked for, per octave band
and never broadband (ADR-0023). A reverb whose measured decay does not track its own
parameter has a bug, however nice it sounds.

This is a tool, not a library anything ships. It depends on `dsp-core` and on nothing in the
plugin, which is what lets it drive the instrument the way a host would rather than the way
the editor does.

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

`src/bin/` is twenty-seven single-purpose measurements and about seven times the lib's size.
That ratio is right: the lib holds what more than one question needs, and a question is a
bin. They stay flat in one directory because cargo only discovers `src/bin/*.rs`, so grouping
them into folders would cost a `[[bin]]` stanza each and a silent miss the first time one was
forgotten. Each bin's header says what it asks and why, which is where the grouping lives.

Always run them `--release`. Debug-build DSP measurement is unusably slow, and output goes to
`out/`, which is gitignored.

A bin asserts nothing by default. It prints a table and the reader draws the conclusion;
tests here cover the measurement functions, not the measurements. Where a bin did carry a
test, the thing under test turned out to belong in the lib, and it moved there.
