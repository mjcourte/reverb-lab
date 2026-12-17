# Reverb

The tail, and nothing in front of it.

One feedback delay network, opened at the dense end of the axis this project is built on.
The Delay is the same structure at the other end — identity matrix, lines independent — and
walking **Density** is what moves between them (ADR-0028). So this is not "the reverb
algorithm" as against "the delay algorithm". It is one algorithm with the knob turned up.

## No early reflections, on purpose

There is no early-reflection stage here at all, and the Reverb exposes no amount of one.

A room's early pattern is this network walked *down* the density axis: at a low density the
same structure is a handful of discrete arrivals rather than a wash, which is what the axis
is for. A separate early stage would be a second way to make a sound the network already
makes, and ADR-0029 is about exactly that — a mode needs a structural obstruction to earn
itself, not convenience.

The full early section, with its own times and taps, belongs to the Lab, which is the
front end that shows the whole parameter set rather than a view of part of it.

## The controls

**Reverb** is the macro column. `Density` walks the axis; `Size` scales the line lengths;
`Decay` is the tail length the preset asks for; `Tone` is the decay's colour, which floors
at 7 kHz inside the loop because below that the tail throbs (`dsp-core/src/controls/README.md`).

`Lines` is one to sixteen. The topology is not a control here: it is locked to continuous
scatter. The matrix is generated from two parameters and never exposed element-wise,
because element-wise control costs the losslessness guarantee (`dsp-core/src/fdn/README.md`). It is
orthogonal at every setting, so sweeping it cannot change the decay — all decay comes from
the explicit per-line gain.

Rings, `Input Focus` and `Separation` are gone from this panel with it. `--bin topology`
measures every ring count against scatter at sixteen lines and finds echo density, mixing
time and T60 flat across all of them; the one figure that moves is L/R correlation, and
only at sixteen rings, where it goes to +1.000 because sixteen rings of one line is
sixteen independent delays. Focus measures as close to a level trade — 4.6 dB down at
full, next to nothing at a quarter and a half. They are a delay-end set of controls, and
the Lab keeps all four.

**Modulation** is three modulators and the picture of what they are doing. `Line Length`
sweeps the read positions, which is the chorus a tail gets from movement. `Feedback Matrix`
rotates the matrix itself; it is safe at any depth because the matrix is orthogonal
throughout. `Input Spread` sweeps where the input enters, from spread over every line
toward one and back — the same quantity `Input Focus` sets, which measures as a level trade
held still and as movement swept: envelope spread goes from 20.8 % to 27.5 % at full depth
and 0.3 Hz (`--bin distribution`). `Line Shape` is the waveform, skew, bias and jitter of
the line sweep, and none of them can cost losslessness, because a line sweep moves a read
position and never touches the matrix.

**Ducking** is the dynamics. There is no gate: gated reverb is a real sound, but it is one
the host already makes with a gate after this plugin, and here it cost a column of seven
controls that are not about the tail. **Output** is the blend, the input menu and the wet
filters — outside every feedback loop, so moving them cannot change how long the tail
lasts, which is what makes them not substitutes for the in-loop damping.

There is no limiter knob. A ceiling is a mastering control and a reverb is a send, so the
Lab keeps it and this panel does not. The limiter still runs, held at its default, which
means the tail is caught before it clips without a control saying it is your job to set
that.

## The presets, measured

Seven, and they are volumes in a continuous space rather than points: a name is only earned
if it measures differently from its neighbours (`--regions` is the check). Decay is per
octave band, because a broadband figure hides the thing that makes a space sound like one
(ADR-0023). Density is the mean normalised echo density over each window, in milliseconds;
`mix` is the mixing time.

```
  preset              asks  250Hz  500Hz   2kHz   8kHz   30-100  100-300  300-800     mix
  Ambience            0.30   0.38   0.31   0.30   0.25    0.543    0.867        -   188ms
  Room                0.80   0.96   0.89   0.79   0.57    0.723    0.918    1.002   218ms
  Chamber             1.50   1.83   1.71   1.48   1.03    0.763    1.010    1.015   108ms
  Plate               2.20   2.33   2.30   2.15   1.30    0.962    1.007    0.997    48ms
  Hall                2.60   3.32   2.95   2.49   1.68    0.630    0.992    1.000   118ms
  Cathedral           6.00   7.74   6.70   5.44   4.08    0.473    0.950    1.009   162ms
  Cloud              14.00  17.36  15.36  11.88   7.51        -    0.919    1.014   188ms
```

Regenerate with `cargo run --release -p dsp-measure --bin presets`. A dash is "never
crossed", not "not measured".

Two things in that table are worth reading rather than skimming.

**The decay asked for is not the decay at every band.** Every preset measures longer at
250 Hz than it asks for and shorter at 8 kHz, because the in-loop damping is what makes a
tail sound like air rather than like a filter sweep. `Cathedral` asks for 6 s and runs 7.74 s
at the bottom against 4.08 s at the top. That spread *is* the space.

**Density early is what separates a plate from a hall.** `Plate` reaches 0.962 in the first
hundred milliseconds and mixes in 48 ms: a plate has no discrete early pattern, it is dense
immediately, which is what a sheet of metal does. `Cathedral` is at 0.473 over the same
window and takes 162 ms to mix — a big room arrives in countable pieces first. The two sit
at nearly the same place on the Density knob; the difference is `Size`, and the table is how
you can tell the knob is doing what the name says.

`Cloud` never crosses the threshold in the first window at all, which is the dash: at a
14-second decay the first hundred milliseconds are still filling.
