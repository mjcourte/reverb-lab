# Voicing

Sines at up to four intervals from every partial the input holds, each placed in the image, added to the input. The detector in `dsp-core/src/dynamics/resonance` finds the partials, `Partials` reads each one's frequency and keeps its identity from block to block, and `dsp_core::Resynth` plays one sine an interval for each. It exists to be heard ahead of a reverb, so a tail can carry a note's octave or fifth without a shimmer's loop. mjcourte/reverb-lab#152 is the issue.

## Why it is a plugin of its own, and has no network

The design in mjcourte/reverb-lab#150 puts the voices ahead of a network so the network reverberates them. Built as an insert that goes before the Reverb or the Lab, it does that already, and it can be heard on any material before anything is decided about a panel in the Lab. Whether it later becomes a stage of the engine is a question that a panel drawing it would answer, and not before.

**It listens to the input and never to its output**, so the voices are fed forward and there is no loop to keep stable. Listening to a tail is the feedback variant, which the Cascade carries as Voice Feedback, under the bound in `dsp-core/src/effects/README.md`.

## The controls

**Interval, Level and Pan, four times.** Each row is a pitch in whole semitones, two octaves either way, a level against the partial it follows, and a pan. At 100 % a sine matches its partial's own level, and zero is off. The pan moves a voice a quarter turn either way from where it starts, so from the centre its ends are hard left and hard right. All four rows are always handed to the component, the silent ones included, because the component glides a gain to zero and dropping a row would cut it.

**Input** is what the voices hear, and it is never applied to the source, as in the Delay. On Mono every voice starts from the centre, which is what a mono source needs. On Stereo each voice starts from where its own partial sits in the input and the pan moves it from there, so a stereo source is voiced in its own image. Both use one detector on the sum: Stereo adds a lock-in reading to each voice, a few multiplies a sample, rather than a second detector, for the reasons in `dsp-core/src/effects/README.md`. It is left out of the presets with Out Gain, because whether a source is stereo is something the player knows and a preset cannot.

**Source** is the input's own level, and a level rather than a Mix, because the voices are added to the input and not traded against it. At zero the voices are heard alone, which is the way to hear what the detector is following.

There are no detector controls. Its thresholds and hold are measured defaults in `dsp-core/src/dynamics/resonance/README.md`, and a player asked to tune the analysis before hearing the result would be doing the measurement's job.

## What to expect of it

The figures are in `dsp-core/src/effects/README.md`. In short, every voice is in tune to well under a cent from 125 Hz up, and every voice arrives about a tenth of a second after its note does and lingers a quarter to half a second after it stops, because that is how long the detector takes to commit and to let go. This suits a tail and not an attack. The bottom two octaves are read least well, and partials closer than about three bins are read as one.

The voices are processed in strides of 64 samples whatever the host's block, so a glide is followed in steps of about a millisecond rather than one host block.

## What it is still missing

- A picture of the partials it is following, which a panel in the Lab would need before this could become a stage of the engine.
