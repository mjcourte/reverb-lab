# multitap: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### A second hard-wired feedback tap

**The idea.** Give the delay one more tap that always feeds back, instead of a share per tap.

**Why it is closed.** Same cost, less reach, and it needs a number anyway: once the second tap has a level into the bus, the budget question is the one being answered, and answering it generally costs nothing more.

### Unnormalised sends, a gain per tap into the bus

**The idea.** Let each tap set its own gain into the feedback bus, which is the obvious reading of "a tap feeds back".

**Why it is closed.** That is the general multi-tap feedback network, whose stability criterion is a different question entirely. Normalising against the base read buys the whole feature at the criterion a single delay already had.

### An output-to-input scalar between two delay engines

**The idea.** With two engines exposed, take each one's output into the other's input behind a coupling scalar.

**Why it is closed.** Every setting at or above 0.5 diverges, at feedback 0.3 as well as 0.9, and the highest stable coupling falls from 0.50 to 0.40 as feedback rises. The engines already spend loop gain on feedback and on four tap sends, so a scalar on top is element-wise control of a two-line feedback matrix, which `../../fdn/README.md` refuses to expose for exactly this reason. It also raised echo density, which is the opposite of what the shipped cross does.

**A rotation** is the usual answer and does not fit: it has to *replace* each engine's self-feedback rather than add to it, and that feedback is internal to two separate objects. Replacing it makes the pair one object holding a 2×2 matrix, which is an FDN.

**Re-run it with** `--bin megacross`, `--bin taproute`.

### A second spine, or a layout enum, for the circular pattern

**The idea.** `Train` and `Cluster` as named layouts, or a second spine beside the first.

**Why it is closed.** Both make a mode out of something that is not one. The only difference between a train and a circle is which side of the base read the pickups sit on; the reads, the loop and the stability criterion are identical, and ADR-0029 wants a structural obstruction. One signed axis is the same reach with no switch.

## Retracted

### A capture that could not see the thing it was capturing

`--bin taps` put the PCM70's Circular Delays layout exactly where it was asked for: 292.0 ms right at -3.00 dB, 584.0 left at -0.00, 875.9 centre at -0.00. On that reading the work was written up as substantially answered.

It was captured at zero feedback. That was deliberate and defensible, since with the loop running the repeats land on top of the taps and no peak is attributable to either. **The mistake was not the capture; it was concluding something about a preset from a measurement with the preset's defining feature switched off.** At feedback 0.5:

```text
 292.0 ms  +1.00   584.0 ms  -0.48   875.9 ms  -0.15
1167.9 ms  -0.15  1459.9 ms  -0.15  1751.9 ms  -0.15
```

The image stops moving after the third arrival and never moves again. "Circular" is the whole point of the preset, and this engine did it twice and then stopped. Both machines put their arrivals on the same grid, which is why the zero-feedback capture looked like a match. The times were right, and the times were never the hard part.
