# tank

The two gain stages a reverb tank sits between: a driver into the input transducer, and a recovery stage reading the output pickup. `TankAmps` is the pair, used by both the main engine and the spring tank.

No new nonlinearity lives here. Both stages are instances of `Valve` or `SolidState` from the character axis (`../../controls/character/README.md`); what this module holds is the *arrangement*, which is the part that is not obvious.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### Why the same block in two places is two effects

A nonlinearity **in front** of a nearly linear network puts harmonics into it as signal. They are then reverberated: a harmonic made at the input reaches a probe through the network's response at `3f` while its fundamental arrives through the response at `f`, so the harmonic ratio drifts only by the difference between two decay rates.

A nonlinearity **behind** the network distorts the tail itself. A compressive stage makes distortion in proportion to level, so as the tail falls the ratio falls with it. The separating statistic is therefore the slope of harmonic ratio against tail level, in dB per dB, which is near zero for the driver and strongly positive for the recovery stage.

Steady state cannot separate them at all, because in steady state neither signal is falling. That is the trap: asked at one level, the two placements measure the same.

### What a drive control's last third costs

A valve's drive is a threshold coming down. At full drive the threshold reaches zero, so the conduction term that moves the operating point is driven by the whole rectified signal rather than by what exceeds a knee. A shift proportional to level is **scale invariant**, giving the same relative distortion at every level, so the stage stops linearising as the tail decays and the two placements converge.

## Decisions

### A tank is bookended by one block in two placements, not by two stages

Two instances of the same device at the same drive, one immediately before the network and one immediately after. The amplifier chosen and how hard it is run are one setting each applied to both stages, because one gain control in an amplifier raises the whole reverb circuit's working level.

It lives in `instrument` rather than with the components. An arrangement of parts around a particular structure is not a part, and this one names a guitar amplifier.

`--bin tank` puts a 400 Hz burst into a 2 s reverb and reads down the tail that follows, observing the third harmonic relative to the fundamental in the same window, against the tail's own level.

Mid-burst, Tube at full drive, the two placements cannot be told apart:

| | H2 dBc | H3 dBc |
|---|---|---|
| bypassed | −62.0 | −67.3 |
| driver only | −15.9 | −33.6 |
| recovery only | −9.6 | −32.0 |

Within 2 dB of each other on the third and 45 dB above the bypassed floor. In the decay they are opposite, as dB of harmonic ratio per dB the tail falls, by least squares over sixty readings a column:

| drive | driver | recovery | gap |
|---|---|---|---|
| 0.25 | −0.39 | +1.14 | 1.53 |
| 0.40 | −0.39 | +1.17 | 1.56 |
| 0.55 | −0.38 | +1.19 | 1.57 |
| 0.70 | −0.38 | +1.14 | 1.52 |
| 0.85 | −0.38 | +0.95 | 1.33 |
| 1.00 | −0.38 | +0.70 | 1.07 |

The driver's figure is **the network's own and not the stage's**, for the reason in the mathematics above: −0.38 is what the two response points cost. The driver sits on that baseline at every drive and for either device, which is what "its distortion is just more signal" means. The recovery stage departs from it by about 1.5 dB/dB.

So the pair is two effects: one puts distortion *into* the reverb, where it is reverberated and decays with everything else, and one makes distortion *out of* the reverb, where it fades as the tail fades. Neither placement can imitate the other.

**The useful travel is the lower two thirds**, which is where the default sits, and the convergence above drive 0.7 is a property of `Valve` rather than of the arrangement. It was harmless on the character axis, where nothing was ever asked to linearise as a signal faded, and it is recorded rather than fixed, because a conduction floor would change all five character devices and their measured table.

Every existing session and preset is bit-identical because the drive defaults to zero, which `the_tank_amplifiers_are_a_wire_until_they_are_driven` checks with the device changed under it.
