# primitives: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how the forms work.

## Retracted

### The clock mapping leans the pitch over as well as the position

The argument was that `d tau / dt` carries a factor `1/(1 - delta m)^2`, which is larger on the long side, so a clock-swept delay should deviate further in pitch going one way than the other. The factor is real and the conclusion does not follow: peak deviation happens where `dm/dt` is largest, which is at `m = 0`, and both crossings of zero see that factor at one. Measured, the mapping leaves the pitch asymmetry at the ratio the LFO's own skew puts there and moves only how far the sweep reaches.

**The general lesson.** A factor that varies across a cycle says nothing about the extremes until you know where in the cycle the extreme falls. Reading only whether the result was lopsided would have confirmed the hypothesis by finding an asymmetry of the wrong kind (ADR-0012).

**Re-run it with** `--bin bbd`, which prints the position ratio and the velocity ratio side by side for exactly this reason.
