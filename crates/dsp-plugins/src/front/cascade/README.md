# Cascade

A reverb whose own resonances ring longer than the rest of its tail. A network at the dense end of the axis, a resonance detector listening to what the network plays, and the partials it finds handed back to the network, where `Fdn::set_resonances` puts a bell in every line's loop so each one decays `Length` times slower. mjcourte/reverb-lab#151 is the issue and `dsp-core/src/fdn/README.md` has the ceiling that keeps the loop stable and the measurements.

## Signal path

```text
                                 ┌────────── bells in every line's loop, Length times slower ◄────────────┐
                                 ▼                                                                         │
 in L/R ──┬────►(+)──► FDN: Decay, Size, Damping ──► wet ──┬──► × Mix ──►(+)──► × Out Gain ──► out          │
          │      ▲                                         │             ▲                                  │
          │      │                                         ▼             │ × (1 − Mix)                      │
          └──────┼─────────────────────────────────────── dry ───────────┘                                  │
                 │                                 detector ──► Partials ──► the loudest, up to the cap ───┘
                 │                                                                │
                 └── voices, next stride ◄── Resynth ◄── Lineage bound ◄── × Interval, × Feedback   (Feedback > 0 only)
```

Both loops start from what the network has just played, not from the input, a stride of 64 samples at a time.

- **Length is a loop in the control, not in the audio.** The partials the detector finds in the tail become bells inside the network's own loop, so those frequencies ring longer while they are still ringing and are let go when they fall under the detector's floor. The network's ceiling keeps each bell's loop gain under one whatever is asked.
- **Feedback is a loop in the audio.** The same partials are voiced at Interval and played into the network on the next stride, so the network rings them, the detector finds them, and the next generation is one interval further on. `Lineage` holds each generation to Feedback times the one before it, and Feedback stops short of one, so every chain dies away.
- **At zero Feedback the voice branch is not run** and the Cascade is the network with bells, to the sample. The bells do not need the voices: Length acts with Feedback at zero.

## Why it is a plugin of its own

It was the way to hear the lengthening before the Lab carried it, and the Lab now does, in its Late stage, through the same `dsp_core::TailLoop` (`dsp-core/src/instrument/README.md`). What stays here is the loop as an insert on any track, with one network and nothing else around it, and its presets, which the Lab cannot play to the bit and so does not offer (ADR-0077). It carries its own network because the lengthening happens inside a loop, so the loop has to be this plugin's.

**It listens to its own tail, not its input.** Bells that follow the input let go a hold time after the note does, which is when the tail begins. Bells that follow the tail stay on what still rings and let go when it falls under the detector's floor. That is a loop in the control and not in the audio, and the ceiling in the network holds whatever the control asks.

## The controls

**Decay (T60), Size and Damping** are the network's own, and Decay is the tail before anything is lengthened. The rest of the network is the density spine at its dense end, as the Reverb's sits.

**Length** is how many times longer the tail's resonances ring than the rest of it, from 1x, which is the network as it ships, to the network's cap of 8x. The bells' width and the detector's thresholds are measured defaults and not dials.

**Feedback and Interval** feed sines back into the network at an interval of each partial the tail holds, so a note gathers its octaves above it, or sinks a fifth at a time, as it fades. Feedback is each voice's level against its partial, up to 90 %, and Interval is a knob over fourths, fifths and octaves either way, stepped because they are a set in order (`../../editor/README.md`). Each voice comes back as a partial and is voiced in turn, and `dsp_core::Lineage` holds each generation to no more than Feedback times the one before, whatever the network does to it, so the chain always dies away. Unison is not on the menu because it would hold a note for ever. Each voice is placed where its partial sits in the tail. At zero the voices are not run and the Cascade is what it was before, to the sample. mjcourte/reverb-lab#152 is the issue, and `dsp-core/src/effects/README.md` has the bound and its measurements.

**Mix and Out Gain** are the send's levels, and the Output menu locks them on a send as it does on the other reverbs.

**Hall, Plain** is the first preset with nothing lengthened, to switch to and back. **Climbing Hall** and **Falling Fifths** are the two with voices fed back.

## What to expect of it

A resonance is lengthened from about a tenth of a second after the detector commits to it, so a short note is lengthened less than a held one. A harmonic the detector stops flagging is not lengthened at all, and the bottom two octaves are read least well. A lengthened band is also louder while the note is held, by up to 6 dB and in neither direction reliably.

Up to eight resonances at once, the loudest first. Two closer than three of their bandwidths are one.

Fed back, the tail is louder, because every generation is rung by the network again. At the middle of the ranges it is about 2 dB; at a 20 s decay, eight times and 90 %, about 12 dB at its loudest. Each generation arrives a tenth of a second or more after the one before, since the detector has to commit to it first, so the climb is a step at a time rather than a sweep, and it follows notes only: noise and attacks are never fed back. The voices cost about 70 ns a sample on noise and up to 210 with all 32 sounding, against the Cascade's 1.26 µs.

## What it is still missing

- A reading of how many resonances are being lengthened and where. The meters speak in decibels, and this is a count and a set of frequencies.
