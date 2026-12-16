# Applications

One file per exported plugin: what it is, what each control does and why the panel has the
shape it has. Everything here would otherwise sit in a module header, and the headers grew
faster than the code did.

The split with the rest of the documentation:

- **A record here** is the standing description of one application. It is rewritten in
  place when the application changes, because it describes what is true now.
- **An ADR** is a decision, written once and amended only by a later record that supersedes
  it. When a page here says "because X", and X took an argument to settle, the argument is
  an ADR and the page cites its number.
- **`docs/engineering-log.md`** is the method: how a thing was measured and what had to be
  retracted when the measurement disagreed. Retractions live there, not here.
- **Measured figures belong to `dsp-measure` and the top-level `README.md`**, which
  regenerate them. A page here names a control and a direction, never a decay time.

| Application | What it is |
| --- | --- |
| [Modulation](modulation.md) | Chorus, vibrato and flange over one swept delay |
| [Tremolo](tremolo.md) | Tremolo, auto-pan and harmonic tremolo, through an amplifier |
| [Phaser](phaser.md) | An allpass cascade, whose notches sit where no delay can put them |
| [Micropitch](micropitch.md) | Two voices, each detuned a little and each able to start late |
| [Spring](spring.md) | A spring tank, and the one operator the network does not have |
| [Dual Delay](delay.md) | Two delay lines, a medium and a sweep over both |
| [Mono Delay](mono.md) | One line read once: the delay with nothing to talk down |
| [Mega Delay](mega.md) | Two tap engines in parallel, each with its own time and grid |
| [Multitap Delay](multitap.md) | One line read from four places, each with its own sweep |
| [Reverb](reverb.md) | One network at the dense end of the axis, and no early reflections |
| [Flutter](flutter.md) | A compressor with an oscillator inside its detector |
| [Ring](ring.md) | One carrier, from slow tremolo to hard ring modulation |

The Lab still carries its description in its module header. It is under three hundred lines
and the header is not yet in the way; it moves here when it is.

