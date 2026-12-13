# 0039. A tap is heard and never recirculated

Accepted.

## Context

R74 asked for multi-tap in the delay, up to four a side, and R72 wants the PCM70's
Circular Delays, whose defining property is that the third tap feeds the output but not
the feedback bus. Both needed the same question answered first: do extra taps feed back?

## Decision

They do not. A tap is an extra read position on a line that already exists, summed into
the output and never returned to the loop. The feedback tap stays exactly where it was,
so the loop length is unchanged and nothing about stability is in question.

This is not a new mechanism. `set_offsets_ms` already moves the output tap away from the
feedback tap — that is why offsetting a channel shifts the whole repeat train later
without changing its spacing — so multi-tap is that one mechanism repeated. The
alternative, where every tap also feeds back, is a genuinely different network with a
different stability criterion, and it is R75's question rather than this one.

**Positions are multiples of the base delay time, not milliseconds.** A tap at 2.0 sits
one delay behind the first repeat whatever the base time is, so a pattern survives a
Range change and follows tempo sync without knowing either exists.

**Taps are not level-normalised, and the FDN's lines are.** The difference is what the
sum means. The network's lines overlap into one wash, so holding loudness steady as lines
are added is right; taps are discrete echoes, and adding an echo should add an echo
rather than quieten the first one. `Decay` keeps the train in proportion instead.

**Spread crossfades the image from the channels to the taps.** At zero, each channel's
taps stay on that channel's side, which is the delay as it has always been. At one, every
tap sits where its own `pan` says, in the same place for both channels. That asymmetry is
deliberate and is the only way a mono source can be given a moving train: a law that
mirrored the two sides would sum back to the centre for exactly the input that needs the
effect most. The consequence is that at full spread the left channel's train stays put
and the right channel's crosses over it.

## Consequences

`Tap` is public and `set_taps` takes a slice, with `TapSpine` as a convenience over it
rather than the only route. The PCM70 layout is why: it wants two hard taps and a centre
one, and a trim on the first, which is exactly what a three-parameter spine does not
produce. The spine is the common case, not the reachable set.

The measurement is `reverb-measure --bin taps`, and getting its metric right took three
attempts worth recording. The peak sample understates a tap by a decibel or two depending
only on where it fell between samples; the windowed energy understates it too, because
the cubic interpolation kernel sums to one but its squares do not; the signed area over a
window is what the kernel preserves, and taking it per channel and combining as a
magnitude is also pan-invariant, which a peak of `|L|+|R|` is not — that reads a centre
tap 3 dB hot. With the area, an even train at 3 dB a tap reads 0.00, -3.00, -6.00 and
-9.00 dB, and the PCM70 layout reads -3.00 right, -0.00 left and -0.00 centre.

R72 is substantially answered: the engine reaches 292 ms right at -3 dB, 584 ms left and
875.9 ms centre. The one gap is that the real preset's third tap is at 888 ms, which is
3.041 base times rather than 3, so the layout is not quite the even train it looks like —
the second tap is an exact double and the third is not.

The cost is four cubic reads a channel at the maximum, on top of the two the feedback
needs. That is the reason `MAX_TAPS` is four and not more, alongside four being where a
train stops reading as separate echoes.

No plugin parameters are exposed yet, by request: the engine API lands first and the
panel waits until the engine features are done.
