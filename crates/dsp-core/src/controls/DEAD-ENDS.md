# controls: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### Asynchronous per-line modulation rates

**The idea.** Line modulation is one oscillator read at sixteen phase offsets, so every line sweeps at the same rate. Several slow oscillators at slightly different rates is the standard answer, and it is a few lines of code.

**Why it is closed.** A prototype gave each line its own oscillator, with rates spread symmetrically about the requested one by a single `spread` control, reproducing the shipped figures exactly at spread 0. At the first operating point tried, small and bright and dense, it looked like a clear win: peakiness 33.2 % against 27.0 %, better even than the 29.6 % of an ideally diffuse reference.

It was not a win. It was one draw against another. Averaged over seven nearby sizes, each of which moves every prime delay length and so gives an independent mode layout, every difference falls inside the measurement's own scatter:

```text
 operating point     spread 0.0      spread 0.3    difference
 plate-ish          30.7 +/- 4.1   29.0 +/- 2.7      -1.6
 hall, dark         24.8 +/- 2.2   24.5 +/- 2.1      -0.3
 cathedral          19.8 +/- 3.1   20.6 +/- 2.2      +0.8
 room               39.1 +/- 4.2   38.8 +/- 4.4      -0.3
```

The apparent six-point win shrank to 1.6 against a scatter of 3.4. The 33.2 % was a high draw and the 27.0 % a low one, from the same distribution. What decorrelation needs is independent *phase*; independent rates matter only where the goal is genuinely incoherent wobble, as on tape.

**What the averaging bought instead**, and it is the more useful result: modulation depth does not merely lower peakiness, it collapses the scatter. From no modulation to 0.7 ms, peakiness goes 46.1 +/- 13.7 to 28.0 +/- 1.1. Unmodulated, how smooth a tail is depends on where the modes happen to fall; modulated, every layout reads the same.

**Re-run it with** `--bin ringing`, which now averages over several sizes and prints the scatter beside every figure.

### Expressing the region space's brightness axis in tone-macro units

**The idea.** Put the space in the units of the controls that exist, which sounds like the principled move.

**Why it is closed.** It bakes the 7 kHz in-loop floor into the space and makes Hall and Cathedral unnameable *by construction*, turning the fault into the specification. The axis had the wrong quantity, not the wrong units.

### Dropping the region space to two axes

**The idea.** Density and tone are enough; size is doing nothing.

**Why it is closed.** Measured. Plate sits at density 0.97 and Cathedral at 0.95, and size tells them apart at 0.7 against 2.0, as it does Hall and Chamber. Collapsing the axis merges landmarks and breaks the falsifiability check the module is built on.

**Re-run it with** `--regions`.

### Fixing the throb so the loop may darken after all

**The idea.** Modulation smooths a tail, so modulate harder and the damping floor can go.

**Why it is closed.** Sweeping modulation depth at Cathedral's settings moves throb from 17.9 % to 16.3 % at twice the shipped maximum depth, and non-monotonically: 0.35 ms reads 18.4 %, worse than no modulation at all. Damping moves the same figure from 17.9 % to 8.0 %. Modulation smears modes; it cannot put back bandwidth that damping removed.

**Re-run it with** `--bin throb`.

### Moving the region centres up into the reachable band

**The idea.** If the controls cannot reach Hall and Cathedral, move Hall and Cathedral.

**Why it is closed.** It makes them brighter than any hall or cathedral, to work around a limit that applies only inside the loop, when the darkness is available outside it.

### Putting decay, size, tone or character on the density spine

**The idea.** The spine drives six settings, so drive the rest too.

**Why it is closed.** Those are the *deviations* a player makes to own a sound. Tone especially: a bright cloud and a dark cloud are equally dense, so putting damping on the spine darkens the reverb for no stated reason.

## Retracted

### Figures taken from a single capture of a scattering metric

`--bin ringing` printed single captures, and a single capture of peakiness moves about four points for no change in setting at all. One figure quoted from it elsewhere, the 29.9 % in `MAX_MOD_DEPTH_MS`'s own docs, was likewise a single draw. Both now carry their scatter, and the bin's "as shipped" line reads the spine instead of a hand-written depth that had gone stale by a factor of thirteen.

### Bass-shelf figures taken on a capture shorter than the band

The measure tool's default capture was `t60 * 2`, which truncates exactly when bass multiply is up: at 4.0x the 125 Hz band read 6.02 s on a 4 s capture against 6.43 s on a long one, and 6.89 s against 7.76 s with the crossover raised. Two of the figures in the shelf record would have been a ninth low. `measure` now scales its default capture by the multiplier, and the general form of the lesson is in ADR-0012.
