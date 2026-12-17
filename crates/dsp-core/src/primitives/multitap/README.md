# multitap

Extra read positions on a delay line, and the spine that places them. `Tap` is one pickup, `TapSpine` the three-parameter convenience over a slice of them, and `pan_gains` the placement law.

A tap is a read position, and what makes it a design question rather than a textbook form is what it is allowed to feed.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### One budget, and why the loop gain cannot be oversubscribed

The base read is pinned at one, each sending tap is weighed against it, and the lot is divided by the total:

```text
    bus = feedback * (base + sum_j s_j * tap_j) / (1 + sum_j s_j)
```

So a round trip sums to the Feedback value however many taps send and however hard. The stability criterion is the one a single delay always had, a loop gain below unity, and no setting can ask for more. `Tap::cross` joins the *same* sum, so routing a tap into another engine's feedback write takes from what circulates here: the pair is then one two-line matrix whose column sums are still the Feedback value.

That is what separates a normalised bus from a general tap matrix. Not the number of taps in it, but that it cannot be oversubscribed. An unnormalised send, each tap with its own gain into the bus, is a multi-line feedback network with a different criterion, and a scalar added on top of two engines' own feedback is element-wise control of a 2×2 matrix, which `../../fdn/README.md` refuses to expose.

### Equal power, and what it costs a mono source

`pan_gains` is `cos`/`sin` of a quarter turn, so the two sides sum to constant power and a hard-panned tap reaches one side at unity and the other not at all. Spread crossfades between the channel's own side and the tap's own pan. At one, every tap sits where its `pan` says, **in the same place for both channels**, which is asymmetric on purpose: a law that mirrored the two sides would sum back to the centre for exactly the input that needs the effect most, a mono source. The consequence is that at full spread the left channel's train stays put and the right channel's crosses over it.

### Measuring a tap's level

Three instruments disagree and only one is right. The **peak sample** understates a tap by a decibel or two depending only on where it fell between samples. The **windowed energy** understates it too, because the cubic interpolation kernel sums to one but its squares do not. The **signed area** over a window is what the kernel preserves, and taken per channel and combined as a magnitude it is also pan-invariant, where a peak of `|L| + |R|` reads a centre tap 3 dB hot. With the area an even train at 3 dB a tap reads 0.00, -3.00, -6.00 and -9.00 dB. `--bin taps`.

## Decisions

### A tap is heard and never recirculated, unless it is given a share

A tap is summed into the output and returned to the loop only through `Tap::send`. The feedback tap itself never moves.

Two positions are fixed by the budget. The base read stays at the modulated base position whatever tap zero's spacing says, because moving it would move the loop length. And a send reads from the **feedback** tap and never from the output offset, `set_offsets_ms` being an output-only control. The same boundary is what lets a tap sweep on its own without reopening the argument: a send reads at the *base* sweep however deep that tap is swinging.

Taps are not level-normalised where the FDN's lines are, because the sum means something different: the network's lines overlap into one wash, so holding loudness steady as lines are added is right, while taps are discrete echoes and adding an echo should add an echo. `Decay` keeps the train in proportion instead.

`MAX_TAPS` is four. Every tap is a cubic read, so a stereo delay at the maximum does eight a sample on top of the two the feedback needs, and four is also where a train stops reading as separate echoes.

### Spacing is signed, and the negative half makes the loop the figure

Positive spacing fills the time after the first repeat; negative fills the time before it, so the base read is the last arrival of the lap rather than the first, and repeating the lap repeats the figure instead of averaging it into a wash. That is the PCM70's Circular Delays: **the loop is the whole pattern, not its first step.**

One axis with a sign rather than a second spine or a layout enum, because the only difference between a train and a circle is which side of the base read the pickups sit on. The reads, the loop and the stability criterion are identical either way, and a mode needs a structural obstruction (ADR-0029).

Two details come with the negative half and both are needed for it to sound like a circle rather than a reversed train. The pans alternate in the order the taps are **heard**, which is reverse index order. And tap zero sits in the **centre** backwards where forwards it faces left, because backwards it is the arrival the lap ends on, and a lap that ends in the middle is what makes the next one read as the same figure coming round again.

Spacing is bounded at -1, where a tap would read at the input itself; the line clamps rather than refusing, so how far back is usable depends on the count, and four taps at -1/3 put the last one at the input.

Measured at base 876 ms with taps at -2/3 and -1/3: 292 ms right at -3.00 dB, 584 left, 876 centre, then 1168 right, 1460 left, 1752 centre, hard panned throughout and decaying 6 dB a lap. An 876 ms lap is three beats at 146 BPM.

### What sends are for is a train that multiplies, not one that bounces

With the loop running and no tap sending, the stereo balance of successive arrivals reads +1.00, -0.48, -0.15, -0.15, -0.15 and never moves again: only the base read recirculates, so what goes round is one fixed mixture that decays. The network already has the property, its arrivals alternating indefinitely at the plex end of the density axis, because the matrix re-mixes everything it circulates and the per-line pans place it again.

**Sends do not buy that.** With the second tap sending, the same layout reads -0.02, -0.28, -0.09, -0.19 after the first two arrivals: each later arrival is a sum of paths through different taps, so it lands near the centre however hard the taps are panned. A single line with fixed per-tap pans and a mono bus can blend, not bounce. The bouncing figure is reachable with no new mechanism at all, by the negative spacings above.

What sends do make is a train that **multiplies**: arrivals at every multiple of the base time rather than at every pattern length, with the loop carrying a blend. That is the multi-head tape machine, where several playback heads feed the record head, and in this engine it is otherwise only reachable by turning the network on, which the delay regime by definition has turned off.

The decay stops being a single exponential. One loop length gives even steps, measured at -6.02 dB an arrival; with a send the same train reads -1.5, -5.3, -3.0, -4.4 dB a step. Decay sets the sum of the rates rather than any one of them, which is what `../../fdn/README.md` says about the network's loops and is now true of the delay as well.

Cost is one interpolated read a channel per sending tap, about 16 ns a sample each: 151 ns with none sending, 199 ns with three. Nothing is paid when no tap sends, because the loop takes its original path.

### A tap's send may be a vector over another engine's lines

`Tap::cross` joins the same normalising sum, so what crosses arrives at the other delay's **feedback write** and not its input, going round at Feedback once rather than twice.

`--bin taproute` sweeps feedback 0.3 to 1.5, send 0 to 0.8 and cross 0 to 1 at two and four taps: **stable everywhere**, including above unity where the delay is already self-oscillating by its own design. That is the budget working, and it is why these knobs need no ceiling where an output-to-input scalar needed one at 0.4. It is live rather than inert: against the uncrossed patch the output differs by up to 0.148 and carries 0.83 of the energy.

Two engines of 290 and 410 ms with four taps each sending 0.35 stay a **delay**, peak echo density 0.29 against the 0.9 that marks the point arrivals stop being countable, so cross-coupled delay lines are not the reverb written again at two lines.

**Density falls** as the cross rises, 0.033 to 0.016 at four taps: routing a tap away simplifies its own engine's loop while the pattern crosses over, so this buys a change of *where each figure lands* and not more arrivals. Anyone reaching for these knobs to thicken a tail is reaching for the wrong control.

`StereoDelay::process_crossed` carries the two buses and the caller owns the buffers, because nothing in `dsp-core` knows a maximum block size and `process` must not allocate. The buses are a block old: a sample-accurate exchange needs the two engines to be one object, and that object is the network this project already has. The general case, tap `j` of line `i` feeding every line, is the network's input matrix, which at `n` lines is genuine element-wise control and belongs with the reverb work.

### Taps may sweep on their own, which stops them being pickups

`depth_scale` and `phase_turns` give each pickup its own excursion and its own place in the oscillator's cycle, which is what a tri-chorus is described by: three voices at 120 degrees, each with its own depth trimmer.

One bucket-brigade line cannot do that. Its taps are positions along one chain driven by one clock, so modulating the clock scales every tap's delay by the same factor, and they can no more disagree about depth than two marks on a ruler can disagree about length. A Dytronics-style tri-chorus has three BBDs with three clocks. So giving the taps their own sweeps stops modelling pickups on one machine and starts modelling several machines fed from one input, which is why reading them off one delay line costs nothing in fidelity: parallel devices given the same input have the same history to read from, and a buffer is that history.

`TapSpine` sweeps every tap alike, because it lays out a repeat train where one medium carries every echo. Voices are the case that can disagree, and they are set tap by tap.
