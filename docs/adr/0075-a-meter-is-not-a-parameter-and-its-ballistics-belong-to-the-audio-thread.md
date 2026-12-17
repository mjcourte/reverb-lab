# 0075 — A meter is not a parameter, and its ballistics belong to the audio thread

## Status

Accepted.

## Context

The Flutter is a compressor, and until now its panel showed every control and no
consequence: a player could see the threshold, the ratio and the swept oscillator, but
nothing on the panel said whether any of it was reaching the signal. A compressor without a
gain-reduction reading is a plugin that asks to be trusted.

Two questions came with the first bar, and both had an obvious answer that was wrong.

**Where the reading lives.** The obvious place is a parameter: the crate already carries
values from the audio thread to the editor that way, `tempo` on the Ring is exactly that,
and a parameter needs no new mechanism. But a parameter is a promise to the host as much as
to the panel (ADR-0032): it appears in automation lanes, it is written into saved state, and
`the_host_sees_exactly_these_parameter_ids` pins it forever. A level is none of those
things. It is not set, not saved and not recalled, and a patch that restored a meter reading
would be restoring a measurement of audio that is not playing.

**Where the ballistics live.** The obvious place is the widget, which is where the drawing
is and where a fall rate looks like a drawing decision. It is not one. A panel repaints at
whatever rate the host and the display agree on, so a meter that fell by a fixed step per
frame would empty faster on a 144 Hz screen than on a 60 Hz one and would be reporting the
screen rather than the signal. The audio thread is the only place that knows how much time a
block was.

## Decision

Meters are a separate `Arc<Meters>` held beside the parameters, carrying atomics the audio
thread writes and the editor reads. The ballistics — instant rise, a stated fall in decibels
a second — run in `Meters::feed`, which the audio thread calls once a block with the block's
peak, the reduction in force and the frame count. `editor::meter` draws the number it is
handed and decides nothing.

## Alternatives

**A parameter per reading, hidden from the host.** The Reverb already holds parameters the
host cannot see (ADR-0074), so the machinery exists. Rejected because held parameters are
still saved with the patch and still carry a default that means something; a meter has no
default worth storing, and the next person to read `param_map` would have to be told that
two of its entries are not settings.

**Ballistics in the widget.** Rejected above: the fall rate would be a function of the
display. It also puts the only moving thing on the panel on the wrong side of the
audio/editor line, where no test can reach it without a window.

**A ring buffer of samples, drawn as a waveform.** A real option, and what a full metering
section would want. Rejected for now as more mechanism than two bars justify: it needs a
lock-free queue, a size that trades latency against memory, and a drawing budget per frame,
against two atomics that cost one store a block.

## Consequences

The reading is not automatable, not saved and not visible to the host, which is correct and
is also a thing someone will eventually ask for. A `Meters` is per plugin instance and
per `Arc`, so a second editor on the same instance sees the same bars, and a plugin that is
never activated reports its rest state rather than nothing.

The widget's cell is a knob's cell exactly, so a meter stands in a knob row without a layout
of its own; a panel that gains a bar gains a knob's width and no height. The Lab's height
model (`COLUMN_KNOB_ROWS`) therefore needs no new row type if a bar ever lands there.

The fall rates are an invention — no measurement sets them — and they are two named
constants rather than numbers in a draw call, so the next person can argue with them in one
place.

## Evidence

`crates/dsp-plugins/src/meters.rs` tests: a peak arrives whole, the level falls at the rate
it claims, the block size is not on the bar, and reduction never reads as a boost.
`the_meters_open_with_nothing_to_report` is the rest state, from the Flutter's own tests.
