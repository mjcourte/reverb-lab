# ADR-0067: A delay's diffusion is not the network's turned down

## Status

Accepted. Closes the three questions #76 was filed to ask.

## Context

`StereoDelay` has never diffused. The allpass primitives were all there, the FDN has used
them per line since the beginning, and `effects/spring.rs` builds a whole tank from them
without a network in sight — nothing had ever been wired into a *delay's* feedback path.
The PCM70 writing behind #25 singles diffusion out as the thing that makes `Circular
Delays` sound like itself, rather than the tap positions, and #25 shipped that layout as a
Multitap preset with no diffusion anywhere near it.

Three questions had to be answered before any of it was worth building, and the ticket was
deliberately filed as `stretch` rather than `ready` because the measurement that answers
them did not exist.

## Decision

### Diffusion is a column of ADR-0028's own table, so it is not a second path

ADR-0028 is the constraint, and reading it settled the question rather than raising it.
Its founding regime table has **four** coordinates — line count, delay length,
cross-coupling and *diffusion* — and the delay occupies the two rows where the diffusion
column reads "none":

| Regime | Lines | Lengths | Cross-coupling | Diffusion |
| --- | --- | --- | --- | --- |
| Comb / coloration | 1–2 | < ~25 ms | none | **none** |
| Discrete delay | 1–2 | > ~50 ms | none or ping-pong | **none** |
| Multi-tap, "plex" | 3–8 | ~20–150 ms | weak | light |
| Reverb | 8–16+ | spread, coprime | full-rank unitary | heavy |

Filling that column is movement along an axis the founding record already drew. ADR-0028
and ADR-0029 forbid a second signal path and a mode switch; one continuous control on the
structure that is already there is neither.

**The overlap is real and is recorded rather than denied.** Measured: at 0.95 feedback and
full diffusion a delay *does* reach the mixing criterion, at 0.172 s for a 20 ms line and
1.467 s for a 160 ms one. Undiffused it never does, at any time or feedback, so diffusion
is what adds this and not something that was already reachable. At 0.70 feedback — where a
delay is actually used — nothing mixes at any delay time, peaking at 0.63 to 0.80 echo
density against the network's 1.0.

So the honest statement is that a short delay with a tail that rings for seconds becomes a
small reverb when it is diffused. That is ADR-0028's first row bending toward its last,
which is what ADR-0028 says the axis does; it is not a second route to the same place,
because the delay never reaches it at long times and never reaches it at ordinary
feedback.

### The diffusers go between the read and the damping

The loop was `damp → character → gain → write`, and the network's own line is
`delay → allpass ×D → damp → gain`. Matching it is the right answer for a stated reason
rather than for symmetry: the existing comment in `process` already names what each stage
stands for — damping is the loss coming off the medium, the character blocks are the
electronics after it, the gain is the level going back on. A diffuser is the *geometry* of
the medium, so it belongs ahead of all three.

### It is its own control and not part of Character

`CharacterSpine` owns the in-loop blocks and their order (ADR-0057, ADR-0058), and the
question was whether a diffuser joins them. It does not. ADR-0058's axis is devices — a
tape machine, an amplifier, a bucket-brigade chip — and a diffuser is not a device; it is
the room the device is in. ADR-0028's table already makes diffusion a coordinate
independent of the others, so folding it into Character would tie it to a medium choice
that has nothing to do with it. It is the first in-loop block that is not a device, which
is what this part of the record is for.

### The ceiling is a third of the network's, and the precursor is why

This is the part that was not anticipated, and it is the useful half of the measurement.

A Schroeder section's impulse response begins with `-g` at **zero** delay, so a chain of
four passes `g^4` of its input through undelayed. With the loop-length correction below,
that straight-through copy lands a chain-length *ahead* of the repeat, where it is a
pre-echo. The network buries it under sixteen lines and a mixing matrix. One delay line
has nothing to bury it behind.

Measured on a 400 ms repeat, with the control scaled against the network's ceiling of 0.8:

| Coefficient | Pre-echo vs the repeat | Peak echo density |
| --- | --- | --- |
| 0.16 | −30.0 dB | 0.772 |
| 0.32 | −15.8 dB | 0.767 |
| 0.48 | −7.1 dB | 0.772 |
| 0.64 | **+6.5 dB** | 0.751 |
| 0.80 | **+11.0 dB** | 0.709 |

Density is flat from 0.16 upward while the precursor rises about 6 dB per tenth of the
control and passes the repeat's own level at 0.64 — past which it is not a smear at all,
it is the repeat arriving early. **The entire top half of the network's range buys a delay
nothing and costs it the one thing a delay is for.** The ceiling is therefore 0.25, which
lands the precursor near −23 dB with the density within noise of the best figure anywhere
in the sweep.

Lowering it fixed a second reading on the way past: the repeat period, taken from the
envelope's autocorrelation, had been reading short by exactly the chain's length at the
top of the range, because the precursor was the sharpest thing in the response and the
statistic locked onto it. At 0.25 the period is exact at every amount and every time.

### The correction comes off the feedback read, not off the base time

An allpass of order `M` has mean group delay `M`, so four in the feedback path lengthen
the loop by their summed lengths and the repeats stop landing where the time knob says.
The network only had to correct its *decay* for that — nobody reads a line length off an
FDN. A delay states its time in dotted eighths and has to correct the *timing*.

Where the correction goes is the whole of whether it works. Shorten the base time and
every output tap moves early with it: the spacing comes out right and the entire train
leads the beat by the chain's length. Shorten only the feedback read and the loop closes
at `(T - G) + G`, which is `T` — the first arrival is at `T` because it is read from the
line and not from the loop, the second at `2T`, and the taps never knew.

Measured by energy centroid rather than by peak, because a diffused repeat is a smear tens
of milliseconds wide and its brightest sample wanders inside it.

### Lengths in milliseconds, capped against the delay time

The network states its per-line diffusers as fractions of their line's delay. That is
right for lines of 23 to 127 ms, where a third of one is still a smear, and wrong for a
600 ms delay, where a third is a second echo. What a diffuser does is set by its length
against the ear's fusion window, not against the loop it sits in, so the lengths are
milliseconds.

Milliseconds do not fit at slapback times: 42 ms of chain does not go into a 20 ms repeat,
and a correction larger than the delay cannot be taken at all. One cap answers both —
a quarter of the delay time, summed — and it scales the whole chain down together rather
than special-casing the short end, so the smear stays proportionate to the repeat all the
way down. It is taken against the shorter of the two lines so both sides get one chain; per
line, a short side and a long side would smear differently and the cap would be heard as a
width.

## Consequences

The chain is skipped entirely at zero amount, and it has to be: it costs about +100 % of
the delay's per-sample time, which is eight Schroeder stages against a baseline cheap
enough for the doubling to show. ADR-0049 forbids bypassing a diffuser chain whose stages
sit at full length, because the chain then appears and disappears as the amount leaves
zero. The same arithmetic permits it here — the lengths scale from the interpolation
floor, so by zero the chain has shrunk to four two-sample stages and the bypass skips a
tenth of a millisecond rather than the thirty the input chain would have lost.

`--bin diffusers` grew a delay-side section, which is what #76 named as the condition for
being `ready`. It prints the period against amount, the density-against-precursor trade
that set the ceiling, and the mixing figures the one-structure question turns on.

**Two network-side diffusion tickets are untouched by this.** #34 is eight *input*
diffusers for the middle of the density range and #50 modulates the allpasses the FDN
already has; neither is about a delay's feedback path, and this record does not bear on
either.
