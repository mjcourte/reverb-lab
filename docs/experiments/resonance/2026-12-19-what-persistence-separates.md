# What persistence separates in a played part

**2026-12-19**

The detector's persistence dial is meant to tell a resonance from a transient: a mode rings and a drum hit does not. On synthetic signals it does exactly that. This asks what it separates in a played guitar part, where every candidate is a note somebody meant to play.

Same take as [the rig against its own DI](2026-12-19-a-rig-against-its-own-di.md).

## Material

A high-gain rhythm guitar take, 288 s, mono, 24 bit, 44.1 kHz. Not committed. About 24,800 blocks of 512 samples.

## Method

```sh
cargo run --release -p dsp-measure --bin resonance -- --wav "<the rig>" --focus-low 150 --focus-high 350 --persistence 0.05
cargo run --release -p dsp-measure --bin resonance -- --wav "<the rig>" --focus-low 150 --focus-high 350 --persistence 0.15
cargo run --release -p dsp-measure --bin resonance -- --wav "<the rig>" --focus-low 150 --focus-high 350 --persistence 0.50
```

The focus band restricts which bins may be flagged and leaves every bin judged against the whole spectrum, so narrowing it does not weaken the reference. The figure is "blocks it led": how often each bin was the most prominent flagged bin.

## What holds and what goes

| Bin | 0.05 s | 0.15 s | 0.50 s | |
| --- | --- | --- | --- | --- |
| 197 Hz | 14598 | 15594 | 17353 | gains a fifth |
| 182 Hz | 4007 | 4549 | 5147 | gains a quarter |
| 212 Hz | 5565 | 5993 | 5723 | holds |
| 154 Hz | 3033 | 2766 | 2248 | loses a quarter |
| 261 Hz | 5875 | 4563 | 2457 | **loses three fifths** |
| 168 Hz | 2913 | 2543 | 1147 | **loses three fifths** |

Peak prominence falls with persistence across every bin, 18.3 to 11.9 dB at 197 Hz, which is the hold averaging a fluctuating excess and is the designed behaviour.

## The reading

**There are two populations in the band, and persistence sorts them.** 182 to 212 Hz survives a half-second hold and gains share as the intermittent competition drops away. 261 and 168 Hz lose three fifths of theirs. Whatever is at 182 to 212 Hz is close to continuously present across 288 s; what is at 261 and 168 Hz comes and goes.

That matches the other note from the same take by a different route: the differential against the DI put the chain's own contribution at 165 to 215 Hz, and this says the same region is the one that does not stop. Two methods, one answer, which is worth more than either alone.

**The dial behaves on real material the way it does on synthetic signals**, which is the first evidence of that. The module's own figures were all taken on noise with a resonance added to it.

## How far this can be trusted

"Blocks it led" is a rank among flagged bins, not an amount. With the focus band set to 150 to 350 Hz the leader is forced into that band, so these counts say which bin most often wins inside the region and say nothing about whether the region as a whole deserves attention. Reading them as a measure of severity would be wrong, and reading the 197 Hz share as "a resonance is present 70 % of the time" would be wronger.

The bins near 200 Hz are about 15 Hz apart here, so 182, 197 and 212 are adjacent and are not independent observations. The honest unit is the group, not the bin.

## Not settled

**Whether 182 to 212 Hz is a fixed resonance or the most-played root.** The cluster sits close to a harmonic series: 197 Hz is near G3, 261 near C4, and 128 Hz, which leads outside this focus band, is near C3. A part that hammers one root would put sustained energy at its harmonics and look like this. The DI differential argues against it being only that, since the chain adds prominence at 168 to 212 Hz that the DI does not have, but it does not rule out both being true at once.

Playing a different riff through the same rig would settle it in one take.
