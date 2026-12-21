# Cascade

A reverb whose own resonances ring longer than the rest of its tail. A network at the dense end of the axis, a resonance detector listening to what the network plays, and the partials it finds handed back to the network, where `Fdn::set_resonances` puts a bell in every line's loop so each one decays `Length` times slower. mjcourte/reverb-lab#151 is the issue and `dsp-core/src/fdn/README.md` has the ceiling that keeps the loop stable and the measurements.

## Why it is a plugin of its own

It is the way to hear the lengthening before deciding whether the Reverb or the Lab should carry it. Those are views of the engine, and the engine runs no stage a panel does not draw, so a control there would be a change to the engine; a chain of its own is a change to nothing else. It carries its own network for that reason, where the Voicing carries none: the lengthening happens inside a loop, so the loop has to be this plugin's.

**It listens to its own tail, not its input.** Bells that follow the input let go a hold time after the note does, which is when the tail begins. Bells that follow the tail stay on what still rings and let go when it falls under the detector's floor. That is a loop in the control and not in the audio, and the ceiling in the network holds whatever the control asks.

## The controls

**Decay (T60), Size and Damping** are the network's own, and Decay is the tail before anything is lengthened. The rest of the network is the density spine at its dense end, as the Reverb's sits.

**Length** is how many times longer the tail's resonances ring than the rest of it, from 1x, which is the network as it ships, to the network's cap of 8x. The bells' width and the detector's thresholds are measured defaults and not dials.

**Mix and Out Gain** are the send's levels, and the Output menu locks them on a send as it does on the other reverbs.

**Hall, Plain** is the first preset with nothing lengthened, to switch to and back.

## What to expect of it

A resonance is lengthened from about a tenth of a second after the detector commits to it, so a short note is lengthened less than a held one. A harmonic the detector stops flagging is not lengthened at all, and the bottom two octaves are read least well. A lengthened band is also louder while the note is held, by up to 6 dB and in neither direction reliably.

Up to eight resonances at once, the loudest first. Two closer than three of their bandwidths are one.

## What it is still missing

- A reading of how many resonances are being lengthened and where. The meters speak in decibels, and this is a count and a set of frequencies.
