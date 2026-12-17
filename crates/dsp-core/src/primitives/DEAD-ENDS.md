# primitives: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how the forms work.

## Rejected

### Allpasses nested under the magnitude filters

An allpass is a filter: it is an LTI system with a transfer function, so by taxonomy `allpass/` belongs under the module the other filters live in. Rejected, because the taxonomy does not stop there. A pure delay is the simplest allpass there is, and `multitap/` is a bank of them, so a folder admitting things by transfer function admits `delay` and `multitap/` too, and three of the six primitives end up under one name that has stopped meaning anything.

These folders divide by what a form is *for*, which `allpass/README.md` states as the first thing about them: unity magnitude is all three share and it is what none of them is for. `effects/README.md` records the same rejection reached from the other direction, when the phaser's first-order section wanted a home.

**What changed instead.** `filter` was the name inviting the question, being broad enough to mean any LTI system while holding only four magnitude shapers. It is `magnitude` now, which names the property that separates the two folders: these change a magnitude response, and an allpass by definition does not.

## Retracted

### The clock mapping leans the pitch over as well as the position

The argument was that `d tau / dt` carries a factor `1/(1 - delta m)^2`, which is larger on the long side, so a clock-swept delay should deviate further in pitch going one way than the other. The factor is real and the conclusion does not follow: peak deviation happens where `dm/dt` is largest, which is at `m = 0`, and both crossings of zero see that factor at one. Measured, the mapping leaves the pitch asymmetry at the ratio the LFO's own skew puts there and moves only how far the sweep reaches.

**The general lesson.** A factor that varies across a cycle says nothing about the extremes until you know where in the cycle the extreme falls. Reading only whether the result was lopsided would have confirmed the hypothesis by finding an asymmetry of the wrong kind (ADR-0012).

**Re-run it with** `--bin bbd`, which prints the position ratio and the velocity ratio side by side for exactly this reason.
