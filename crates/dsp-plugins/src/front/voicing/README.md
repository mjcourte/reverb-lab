# Voicing

Sines at up to four intervals from every partial the input holds, heard only through a pair of rooms and mixed against the input. The detector in `dsp-core/src/dynamics/resonance` finds the partials, `Partials` reads each one's frequency and keeps its identity from block to block, and `dsp_core::Resynth` plays one sine an interval for each. The sines go only into the rooms, so a note's octave or fifth arrives as part of a tail and never as a test tone over the source. mjcourte/reverb-lab#152 is the issue.

## Signal path

```text
 in L/R ──┬──────────────────────────────────────────── dry × (1 − Mix) ──────────────────────────────────────┐
          │                                                                                                    ▼
          ├──► detector, on L+R ──► Partials ──► Resynth: four rows of Interval, Level, Pan ──┬─► voices L ──► room L ─┐
          │                                          ▲                                       └─► voices R ──► room R ─┴─► × Mix ──►(+)──► × Out Gain ──► out
          └── Stereo only: where each partial sits ──┘                                            each room heard on its own side
```

- **Forward only.** The detector hears the input and never the output, so nothing the voices do comes back to the analysis and there is no loop to keep stable.
- **The voices are heard only through the rooms.** A sine over its own source is a test tone, so the voices go into the rooms and the source goes beside them.
- **Two mono rooms, one a side**, because one stereo network sends a held sine to whichever side its pitch lands on, and a Pan would not hold.

## Why it is a plugin of its own, and carries rooms of its own

The design in mjcourte/reverb-lab#150 puts the voices ahead of a network so the network reverberates them. The Lab now carries the voices in its Late stage, through the same `dsp_core::PartialVoices`, played into its one network (`dsp-core/src/instrument/README.md`). What stays here is what that network cannot do: the two rooms below, and with them Pan and Input, which a single network would not hold. So do the presets, which the Lab cannot play to the bit (ADR-0077).

**The voices are heard only through rooms.** A sine played dry over its source is a test tone however well it is tuned, and an insert ahead of a reverb still sends it dry to whatever comes after. So the voices feed a network and only the network is heard, and the source passes beside it. The rooms are the dense end of the axis with only Decay and Damping on the panel: a stub, enough to put the voices in a space.

**Two rooms, one a side, and not one stereo network.** One network's feedback matrix decides where a held sine comes out by its frequency, not by where it went in. A voice panned hard right into one network, even with its stereo input fully on, came out 9.7 dB louder on the left at 880 Hz and 14 dB louder on the right at 622 Hz: which side it lands on is the note's, and the same scatter held at every note tried. So each side of the voices feeds a room of its own, mono, and each room is heard on its own side alone. A voice panned to one side is then only in that room, at least 145 dB down on the other. The right room is 13 % larger, so a centred voice reaches the two sides through two different rooms and is heard wide; the price is that a centred held note leans a few dB one way or the other with its pitch, up to 8 dB at the notes tried. Two rooms cost twice one.

**It listens to the input and never to its output**, so the voices are fed forward and there is no loop to keep stable. Listening to a tail is the feedback variant, which the Cascade carries as Voice Feedback, under the bound in `dsp-core/src/effects/README.md`.

## The controls

**Interval, Level and Pan, four times.** Each row is a pitch in whole semitones, two octaves either way, a level against the partial it follows, and a pan. At 100 % a sine matches its partial's own level, and zero is off. The pan moves a voice a quarter turn either way from where it starts, so from the centre its ends are hard left and hard right. All four rows are always handed to the component, the silent ones included, because the component glides a gain to zero and dropping a row would cut it.

**Shape** is every voice's waveform, on the LFOs' axis: triangle to the left, sine at the centre, square to the right. Each is a band-limited series of odd harmonics, so a voice near the top loses harmonics rather than folding them back (`dsp-core/src/effects/README.md`). Every preset is a chord of sines, as the Voicing was before it had a shape.

**Input** is what the voices hear, and it is never applied to the source, as in the Delay. On Mono every voice starts from the centre, which is what a mono source needs. On Stereo each voice starts from where its own partial sits in the input and the pan moves it from there, so a stereo source is voiced in its own image. Both use one detector on the sum: Stereo adds a lock-in reading to each voice, a few multiplies a sample, rather than a second detector, for the reasons in `dsp-core/src/effects/README.md`. It is left out of the presets with Out Gain, because whether a source is stereo is something the player knows and a preset cannot.

**Decay and Damping** are the rooms', both rooms together, from the same ranges as the Cascade's. The presets set them; Voices Only sets the shortest and brightest room, which is as near to dry as the voices come.

**Mix, Insert and Send** are the reverbs' own, from `crate::params::OutputMode`. Mix trades the input against the rooms: at zero the plugin is a wire, and at full the voices are heard alone, which is the way to hear what the detector is following. Choosing Send sets Mix to full and Out Gain to unity, choosing Insert puts back what they were, and while Send holds the presets leave both alone. The first build had a Source level here instead, on the argument that the voices are added to the input and not traded against it, but with the voices inside rooms the plugin is a reverb in all but name, and a reverb's controls are the ones a player reaches for. The ids changed with it, so a session saved before keeps its intervals and loses its Source.

There are no detector controls. Its thresholds and hold are measured defaults in `dsp-core/src/dynamics/resonance/README.md`, and a player asked to tune the analysis before hearing the result would be doing the measurement's job.

## What to expect of it

The figures are in `dsp-core/src/effects/README.md`. In short, every voice is in tune to well under a cent from 125 Hz up, and every voice arrives about a tenth of a second after its note does and lingers a quarter to half a second after it stops, because that is how long the detector takes to commit and to let go. This suits a tail and not an attack. The bottom two octaves are read least well, and partials closer than about three bins are read as one.

The voices are processed in strides of 64 samples whatever the host's block, so a glide is followed in steps of about a millisecond rather than one host block.

It costs about 2.0 µs a sample on noise (`cargo bench -p dsp-bench --bench plugin -- suite/`), most of it the two rooms; the Cascade, with one network and the same detector, is about 1.3.
## What it is still missing

- A picture of the partials it is following.
