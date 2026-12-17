# tank: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### A gain stage in front of the recovery stage

**The idea.** A recovery stage amplifies a very small pickup signal by a lot, so it needs input gain to reach its own knee.

**Why it is closed.** Measured, the network's peak output *exceeds* its peak input by between 1.4 and 10.3 dB depending on the mode layout, because modes sum. Both stages see at least as much as drove the tank, so lowering the valve's threshold reaches the signal without any input gain, and the ceiling stays at full scale rather than at `1/gain`.

Worth stating plainly, because it would otherwise look like a missing feature: a gain in front with makeup behind would have been *safe* here in a way it is not in the delay, neither stage being inside the network's recirculation, so a ceiling here cannot shorten the decay. The reason there is no gain is that the measurement said none was needed.

**Re-run it with** `--bin tank`.

### Two independent drives, one per placement

**The idea.** The driver's reverberated fuzz and the recovery stage's breaking-up tail are genuinely different sounds, so give each its own control.

**Why it is closed.** Defensible, and still not the minimum that delivers the pair. One control is, and the measurement deliberately drives each alone to keep the claim clean. The ratio between the two is one constant if a second control is ever wanted.

### Noise on the recovery stage

**The idea.** A high-gain stage reading a tiny pickup is where an amp's hiss comes from.

**Why it is closed.** It is a separable claim, and a reverb that hisses at idle is a different product decision from one that distorts. It should be asked for rather than assumed.

### A `Placement` switch, as the delay has

**The idea.** The delay lets its character blocks move in and out of the loop, so let the tank stages move too.

**Why it is closed.** There is nothing to switch between. Both stages are always in circuit, as they are in the amplifier, and the drive at zero is the clean position.

## Retracted

### Five measurements that lied first, all from one bench

Each is a trap the next person would fall into.

1. **The driver was never in the chain.** The edit that was meant to place it matched nothing, so
   for an hour every reading of it was exactly a bypassed pair — the sound was plausible, the code
   read correctly, and the numbers were a lie.
   `each_tank_stage_is_wired_to_its_own_end_of_the_network` exists for this: it asserts that
   driver-only differs from bypassed, that recovery-only does, and that the two differ from each
   other, which also catches one stage being called in both places.
2. **One capture is not a measurement.** The per-probe ratio scatters by tens of dB between mode
   layouts, because the harmonic and its fundamental travel through independent responses. The
   first table read −30, −27, −48, −38, −36 dBc down a column that should have been flat. Six
   layouts, two tones and a regression over all sixty readings is what made the trend visible.
3. **The limiter was in the measurement.** `MAX_CEILING_DB` is 0 dBFS and cannot be lifted out of
   the way, so a bench with the wet path at unity measures the limiter too: the peak read exactly
   1.000 at five of six sizes. Both stages sit ahead of Late Level, so trimming there is the way
   out.
4. **A hard-gated burst sets a floor.** Its edges are broadband, the network reverberates them,
   and that lands in the harmonic's bin: every column bottomed out near −55 dBc at once.
   Raised-cosine ends let the ratio keep falling.
5. **A single probe frequency cannot see rate-dependence**, which is the same mistake the tape
   hysteresis work records for loop area, reached from a different direction.

### Judging the two placements in steady state

Mid-burst the two measure within 2 dB of each other on the third harmonic, both 45 dB above the bypassed floor. Asked that way the answer is that the two placements are the same effect, which is wrong: neither signal is falling in steady state, and falling is the whole difference. The slope down the decay is the statistic that separates them, and it is what `--bin tank` now reports.
