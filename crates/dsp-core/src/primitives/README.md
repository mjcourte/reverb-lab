# primitives

The building blocks, none of which knows what it is part of: a delay line, the three
allpass forms in `allpass/`, a filter, an envelope follower, an LFO, and a bank of taps.
Everything else in the crate is assembled from these, so a change here is felt in every
module above it.

`allpass/README.md` carries that folder's own decisions. The decisions below are all about
`multitap`, which is the only primitive here with a design argument rather than a textbook
form: a tap is a read position, and what makes it a design question is what it is allowed
to feed.

## Decisions

### A tap is heard and never recirculated

A tap is an extra read position on a line that already exists, summed into the output and
never returned to the loop. The feedback tap stays exactly where it was, so the loop length
is unchanged and nothing about stability is in question.

This is not a new mechanism. `set_offsets_ms` already moves the output tap away from the
feedback tap — that is why offsetting a channel shifts the whole repeat train later without
changing its spacing — so multi-tap is that one mechanism repeated. The alternative, where
every tap also feeds back, is a genuinely different network with a different stability
criterion, and it is deliberately a separate question.

**Positions are multiples of the base delay time, not milliseconds.** A tap at 2.0 sits one
delay behind the first repeat whatever the base time is, so a pattern survives a Range
change and follows tempo sync without knowing either exists.

**Taps are not level-normalised, and the FDN's lines are.** The difference is what the sum
means. The network's lines overlap into one wash, so holding loudness steady as lines are
added is right; taps are discrete echoes, and adding an echo should add an echo rather than
quieten the first one. `Decay` keeps the train in proportion instead.

**Spread crossfades the image from the channels to the taps.** At zero, each channel's taps
stay on that channel's side, which is the delay as it has always been. At one, every tap
sits where its own `pan` says, in the same place for both channels. That asymmetry is
deliberate and is the only way a mono source can be given a moving train: a law that
mirrored the two sides would sum back to the centre for exactly the input that needs the
effect most. The consequence is that at full spread the left channel's train stays put and
the right channel's crosses over it.

`Tap` is public and `set_taps` takes a slice, with `TapSpine` as a convenience over it
rather than the only route. The PCM70 layout is why: it wants two hard taps and a centre
one, and a trim on the first, which is exactly what a three-parameter spine does not
produce. The spine is the common case, not the reachable set.

The cost is four cubic reads a channel at the maximum, on top of the two the feedback needs.
That is the reason `MAX_TAPS` is four and not more, alongside four being where a train stops
reading as separate echoes.

**Getting the measurement right took three attempts, and they are worth recording.** The
peak sample understates a tap by a decibel or two depending only on where it fell between
samples. The windowed energy understates it too, because the cubic interpolation kernel sums
to one but its squares do not. The signed area over a window is what the kernel preserves,
and taking it per channel and combining as a magnitude is also pan-invariant, which a peak
of `|L|+|R|` is not — that reads a centre tap 3 dB hot. With the area, an even train at 3 dB
a tap reads 0.00, -3.00, -6.00 and -9.00 dB, and the PCM70 layout reads -3.00 right, -0.00
left and -0.00 centre. `--bin taps` is the measurement.

### Tap spacing is signed, and the negative half is where the loop is the figure

`TapSpine`'s spacing is signed. Positive fills the time after the first repeat; negative
fills the time before it, so the base read is the last arrival of the lap rather than the
first, and repeating the lap repeats the figure.

The PCM70's Circular Delays is a figure that comes round: three arrivals across the field,
and every repeat plays the figure again rather than smearing it into a wash. The way it was
reached was unexpected — **the loop is the whole pattern, not its first step.** The base read
sits at the end of the figure and the earlier arrivals are shorter reads on the same line. A
tap spine that only counts forwards cannot express that: its taps fill the time *after* the
first repeat, so a pattern is a train that marches away from the loop and each lap averages
into the last. That layout needed `Tap` set element by element, which is exactly what the
spine exists to avoid, since four taps times three numbers is a space where most points are
not patterns.

Three other ways to add it were available. **A second spine**, or **a layout enum**
(`Train`, `Cluster`) — both of which make a mode out of something that is not one. Or
**per-tap controls**, which the module header already argues against. One axis with a sign is
none of those: the only difference between a train and a circle is which side of the base
read the pickups sit on, the reads and the loop and the stability criterion are identical
either way, and a mode needs a structural obstruction (ADR-0029).

Two details come with the negative half, and both are needed for it to sound like a circle
rather than a reversed train. The pans alternate in the order the taps are **heard**, which
is reverse index order. And tap zero sits in the **centre** backwards, where forwards it
faces left — backwards it is the arrival the lap ends on, and a lap that ends in the middle
is what makes the next one read as the same figure coming round again.

Spacing is bounded at -1, where a tap would read at the input itself; the line clamps rather
than refusing, so how far back is usable depends on the count. Four taps at -1/3 put the last
one at the input. Positions stay multiples of the base time, so the figure follows Range and
tempo sync without knowing they exist. An 876 ms lap is three beats at 146 BPM.

### A tap may be given a share of the feedback bus, and the shares cannot exceed it

`Tap::send` gives a tap a share of the feedback bus. Zero is the plain heard-only tap above.

The problem it was reached for: this engine's repeats do not keep moving around the image.
With the loop running, the stereo balance of successive arrivals reads +1.00, -0.48, -0.15,
-0.15, -0.15 and never moves again, because only the base read recirculates — so what goes
round is one arrival, a fixed mixture that only decays. The network already has the property
and was measured having it: at the plex end of the density axis its arrivals alternate
indefinitely, because the matrix re-mixes everything it circulates and the per-line pans place
it again. The question was how the *delay* regime gets it, since `stereo_delay` exists so that
turning the late level to zero leaves a usable delay.

The shares are **shares, not gains**. The base read is pinned at one, the sends are weighed
against it, and the lot is divided by the total, so a round trip sums to the Feedback value
however many taps send and however hard they send. The stability criterion is therefore the one
the delay always had — a single loop gain below unity — and no setting can ask for more. That
is what separates this from a general tap matrix: not the number of taps in the bus, but that
the bus cannot be oversubscribed.

Two positions are fixed by that decision. The base read stays at the modulated base position
whatever tap zero's spacing says, because moving it would move the loop length. And a send reads
from the feedback tap and never from the output offset, for the same reason — `set_offsets_ms`
is an output-only control and must stay one. The same boundary is what lets a tap have its own
sweep without reopening the stability argument: a tap's send reads at the *base* sweep however
that tap is set, because what circulates must not depend on how deep a voice happens to be
swinging.

**A second hard-wired feedback tap** was the first proposal: same cost, less reach, and it would
have needed a number anyway. **Unnormalised sends**, each tap with its own gain into the bus, is
the general multi-tap feedback network, whose stability criterion is a different question
entirely. Normalising buys the whole feature at the old criterion.

**Nothing at all is the alternative that matters, and the measurement here is why this record
exists.** The preset that prompted it turns out to be reachable with no new mechanism: put the
base read at the *end* of the pattern and the earlier arrivals at negative spacings — shorter
reads on the same line, causal and already supported — and what recirculates is the whole
pattern, so the pattern repeats. At base 876 ms with taps at -2/3 and -1/3, the measured train
is 292 ms right at -3.00 dB, 584 left, 876 centre, then 1168 right, 1460 left, 1752 centre,
hard-panned throughout and decaying 6 dB a lap. That is the preset, and it is what "circular"
means.

**Sends do not produce that sound.** With the second tap sending, the same layout reads balance
-0.02, -0.28, -0.09, -0.19 after the first two arrivals: each later arrival is a sum of paths
that arrived through different taps, so it lands near the centre however hard the taps are
panned. A single line with fixed per-tap pans and a mono bus cannot bounce by sending; it can
only blend.

What sends are for is therefore the sound they *do* make: a train that **multiplies**, arrivals
filling in at every multiple of the base time rather than at every pattern length, with the loop
carrying a blend. That is the multi-head tape machine arrangement, where several playback heads
feed the record head, and in this engine it is otherwise only reachable by turning the network
on — which the delay regime, by definition, has turned off.

The decay stops being a single exponential. One loop length gives even steps, measured at -6.02
dB an arrival; with a send the same train reads -1.5, -5.3, -3.0, -4.4 dB a step. Decay sets the
sum of the rates rather than any one of them, which is what `../fdn/README.md` already says about
the network's loops, now true of the delay as well. A sending pattern also has a quieter first
repeat, because the base read gave up part of its share: visible rather than hidden, and the
price of the bus summing to one.

Cost is one interpolated read a channel per sending tap, about 16 ns a sample for each — 151 ns
with none sending, 199 ns with three. Nothing is paid when no tap sends, because the loop takes
its original path.

### A tap's send is a vector over the lines, normalised in one budget

`Tap::cross` joins `Tap::send` and the base read in the *same* normalising sum, so routing a tap
out of its delay takes from what circulates there rather than adding to it.

The problem was parity: with two delay engines exposed, the obvious move is to cross-feed them,
taking each one's output into the other's input behind a scalar. `--bin megacross` measured it at
two engines of 290 and 410 ms, four taps each sending 0.35. It stays a **delay** — peak echo
density 0.29 against the 0.9 that marks the point arrivals stop being countable — so the worry
that cross-coupled delay lines are the reverb written again does not bite at two lines. But every
setting at or above 0.5 diverges, at feedback 0.3 as well, and the highest stable coupling falls
from 0.50 to 0.40 as feedback goes 0.3 to 0.9.

That failure has a name here: the engines already spend loop gain on feedback and on four tap
sends, so a scalar added on top is element-wise control of a two-line feedback matrix, which is
exactly what `../fdn/README.md` refuses to expose and for exactly this reason. **A rotation** is
the usual answer and does not fit: it has to *replace* each engine's self-feedback rather than
add to it, and that feedback is internal to two separate objects. Replacing it makes the pair one
object holding a 2×2 matrix, which is an FDN.

So what crosses joins the other delay's **feedback write**, not its input, so it goes round at
Feedback once rather than twice. The pair is then one two-line matrix whose column sums are still
one, and the round trip is still the Feedback value — the same guarantee a single delay with
sending taps gets, extended to two. `StereoDelay::process_crossed` carries the two buses, and the
caller owns the buffers, because nothing in `dsp-core` knows a maximum block size and `process`
must not allocate.

`--bin taproute` sweeps feedback 0.3 to 1.5, send 0 to 0.8 and cross 0 to 1 at two and four taps:
**stable everywhere**, including above unity, where the delay is already self-oscillating by its
own design and the cross cannot be blamed for it. That is the guarantee working, and it is why
these knobs need no ceiling while the scalar needed one at 0.4. It is live rather than inert:
against the uncrossed patch the output differs by up to 0.148 and carries 0.83 of the energy.

**Density falls** as the cross rises — 0.033 to 0.016 at four taps. Routing a tap away simplifies
its own engine's loop while the pattern crosses over, so this buys a change of *where each figure
lands*, not more arrivals. The uncoupled scalar raised density and could not be held stable; this
holds and does the other thing. Anyone reaching for these knobs to thicken a tail is reaching for
the wrong control.

The buses are a block old. A sample-accurate exchange needs the two engines to be one object, and
that object is the network this project already has. The general case — tap `j` of line `i`
feeding every line — is the network's input matrix: at two lines the vector is one extra knob per
tap and the budget argument holds it safe, but at `n` it is a genuine element-wise matrix, which
is the thing the FDN will not expose. That generalisation belongs with the reverb work.

## Retracted

### A capture that could not see the thing it was capturing

`--bin taps` put the PCM70's Circular Delays layout exactly where it was asked for: 292.0 ms right
at -3.00 dB, 584.0 left at -0.00, 875.9 centre at -0.00. On that reading the ticket was written up
as substantially answered.

It was captured at zero feedback. That was deliberate and defensible, since with the loop running
the repeats land on top of the taps and no peak is attributable to either. **The mistake was not
the capture; it was concluding something about a preset from a measurement with the preset's
defining feature switched off.** At feedback 0.5:

```text
 292.0 ms  +1.00   584.0 ms  -0.48   875.9 ms  -0.15
1167.9 ms  -0.15  1459.9 ms  -0.15  1751.9 ms  -0.15
```

The image stops moving after the third arrival and never moves again. "Circular" is the whole
point of the preset, and this engine does it twice and then stops. The cause follows directly from
a tap being heard and never recirculated: the delay feeds back its base tap alone, so what goes
round the loop is a fixed mixture that decays, where the PCM70 sums its first two taps *into* the
feedback bus and re-pans the recirculating signal on every pass. Both machines put their arrivals
on the same grid, which is why the zero-feedback capture looked like a match. The times were
right, and the times were never the hard part.
