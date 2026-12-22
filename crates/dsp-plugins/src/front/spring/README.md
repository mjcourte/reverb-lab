# Claude

# Spring

A spring tank and the amplifier it sits in. Four controls, because that is about how many things there are to do to a tank.

| Control | What it is |
| --- | --- |
| Tank Size | Scales all three spring lengths together, in both channels |
| Drive | How hard the driver is hit, through the amplifier stages |
| Emphasis | A lift before the tank and the matching cut after it, from one knob |
| Spring Mix | The blend against the dry, plus Out Gain beside it |

## Signal path

```text
 in L ─┬─► Emphasis lift ─► Drive ─┬─► spring 1 ─┐
       │                           ├─► spring 2 ─┼─► Σ ─► pickup stage ─► Emphasis cut ─► × Spring Mix ─┐
       │                           └─► spring 3 ─┘                                                      (+)─► × Out Gain ─► out L
       └──────────────────────────────────────────────────────────────────── × (1 − Spring Mix) ───────┘
 in R ─► the same, a second tank of the same lengths; the two never meet
```

- **Drive is in front of the springs**, so what the tank is given is already clipped and what comes back is a reverb of a distortion.
- **One pickup reads all three springs**, so the recovery stage sees their sum.
- **Emphasis is a matched pair**, a lift before and the same cut after, so it changes what the springs and the drive are given and puts the tone back on the way out, exact at DC and close at the top.

## Why it is not the Reverb plugin with a preset

A chain over `dsp_core::SpringTank`, not a view of `Engine` (ADR-0053). Dispersion is a different operator rather than a setting of the network, so no coefficient of the FDN reaches it: `dsp-core/src/effects/README.md` has the obstruction and the section that answers it, `dsp-core/src/effects/DEAD-ENDS.md` has the two structures that do not, and S1 is the ticket. `--bin spring` is the measurement throughout.

What the panel adds to the component is the amplifier around it and the emphasis pair, whose arithmetic and cost are in `dsp-core/src/instrument/README.md`.

## Dual mono: one tank per channel

A tank in an amplifier is mono in and mono out, one driver and one pickup, and this runs **two of them**, one per channel: two amplifiers standing side by side rather than one tank shared between the speakers. `dsp-core/src/effects/DEAD-ENDS.md` is why it is not one tank panned.

- **A mono source comes back mono.** Both channels run identical lengths and never meet, so identical inputs give bit-identical outputs. A test asserts that exactly, with no tolerance, because a tolerance would hide the stray cross-channel term it exists to catch.
- **A stereo source keeps its own image.** Neither side is mixed into the other at any point.

Both channels run the *same* lengths on purpose. Detuning them would make a mono source come back stereo, which is the thing this arrangement exists to stop.

It costs twice the springs, and the dispersion cascade is the expensive part: sixty-four first-order sections each, three springs, two channels, three hundred and eighty-four sections a sample. Measured at **950 ns a stereo frame, about 4.6 % of one core at 48 kHz**, and nothing else in the chain doubled.

## There is no decay control

A spring rings for as long as a spring rings, and a knob for it would be a control over something the tank already decides. A test says so, because the temptation to add one is real.

## What is not modelled

The second, descending, wideband chirp series is absent, named here so its absence is a decision rather than an oversight: adding it means a second parallel loop, most of the cost of the first for something 30 dB down. The stretch is a whole number of samples, so `fC` lands on a grid, 4.8 kHz or 4.0 kHz at 48 kHz rather than the 4.4 kHz asked for. Clank, the nonlinear rattle of a spring struck hard, is a separate structural toggle under ADR-0029, which is where S1 assigns it; the drive gets part of the way there through the amplifier stages.
