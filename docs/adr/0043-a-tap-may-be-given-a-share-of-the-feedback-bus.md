# ADR-0043: A tap may be given a share of the feedback bus, and the shares cannot exceed it

## Status

Accepted. Qualifies ADR-0039, which said a tap is heard and never recirculated; that is
still the default and now has one exception.

## Context

R72 wants the PCM70's Circular Delays, whose defining property is that the repeats keep
moving around the image. This engine's repeats do not. With the loop running, the stereo
balance of successive arrivals reads +1.00, -0.48, -0.15, -0.15, -0.15 and never moves
again: ADR-0039 recirculates the base read alone, so what goes round is one arrival, a
fixed mixture that only decays. The real machine sums two of its taps into the feedback
bus, so the circulating signal is re-panned on every pass.

The network already has this property and was measured having it (`plex`, and the log
entry on what the network re-pans): at the plex end of the density axis its arrivals
alternate indefinitely, because the matrix re-mixes everything it circulates and the
per-line pans place it again. The question was how the *delay* regime gets it, since
`stereo_delay` exists so that turning the late level to zero leaves a usable delay.

## Decision

`Tap::send` gives a tap a share of the feedback bus. Zero is ADR-0039's tap exactly.

The shares are **shares, not gains**. The base read is pinned at one, the sends are weighed
against it, and the lot is divided by the total, so a round trip sums to the Feedback value
however many taps send and however hard they send. The stability criterion is therefore the
one the delay always had — a single loop gain below unity — and no setting can ask for
more. That is what separates this from R75's tap matrix: not the number of taps in the bus,
but that the bus cannot be oversubscribed.

Two positions are fixed by that decision. The base read stays at the modulated base
position whatever tap zero's spacing says, because moving it would move the loop length. A
send reads from the feedback tap and never from the output offset, for the same reason —
`set_offsets_ms` is an output-only control and must stay one.

## Alternatives

**A second hard-wired feedback tap**, which is how R72 first proposed it. Same cost, less
reach, and it would have needed a number anyway.

**Unnormalised sends**, each tap with its own gain into the bus. This is the general
multi-tap feedback network, whose stability criterion is a different question entirely and
is deliberately R75's. Normalising buys the whole feature at the old criterion.

**Nothing at all, and this is the alternative that matters.** R72's preset turns out to be
reachable with no new mechanism: put the base read at the *end* of the pattern and the
earlier arrivals at negative spacings — shorter reads on the same line, which is causal and
already supported — and what recirculates is the whole pattern, so the pattern repeats. At
base 876 ms with taps at -2/3 and -1/3, the measured train is 292 ms right at -3.00 dB, 584
left, 876 centre, then 1168 right, 1460 left, 1752 centre, hard-panned throughout and
decaying 6 dB a lap. That is the preset, and it is what "circular" means.

Sends do **not** produce that sound, which is the measurement this record exists to keep.
With the second tap sending, the same layout reads balance -0.02, -0.28, -0.09, -0.19 after
the first two arrivals: each later arrival is a sum of paths that arrived through different
taps, so it lands near the centre however hard the taps are panned. A single line with fixed
per-tap pans and a mono bus cannot bounce by sending; it can only blend.

## Consequences

What sends are for is therefore not R72 but the sound they do make: a train that
*multiplies*, arrivals filling in at every multiple of the base time rather than at every
pattern length, with the loop carrying a blend. That is the multi-head tape machine
arrangement, where several playback heads feed the record head, and in this engine it is
otherwise only reachable by turning the network on — which the delay regime, by definition,
has turned off.

The decay stops being a single exponential. One loop length gives even steps, measured at
-6.02 dB an arrival; with a send the same train reads -1.5, -5.3, -3.0, -4.4 dB a step.
Decay sets the sum of the rates rather than any one of them, which is what ADR-0042 already
says about the network's loops, now true of the delay as well.

A sending pattern has a quieter first repeat, because the base read gave up part of its
share. This is visible rather than hidden: it is the price of the bus summing to one.

Cost is one interpolated read a channel per sending tap, measured at about 16 ns a sample
for each — 151 ns with none sending, 199 ns with three. Nothing is paid when no tap sends,
because the loop takes its original path.

## Evidence

`reverb-measure --bin taps` holds all of it: the pinned train, the two sending variants, the
cluster-as-loop arrangement that reaches the preset, and the cost table. Four tests in
`stereo_delay`: that a pattern which sends nothing is the loop as it was and that the
normalisation is continuous at zero; that sends share the feedback gain rather than adding
to it, checked at feedback 0.95 with every tap sending; that a send reads from the feedback
tap, checked by the output offset being a pure shift of the whole train; and that a cluster
which is the loop repeats its pattern, which is R72's acceptance test.
