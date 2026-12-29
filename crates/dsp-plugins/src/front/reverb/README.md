# Reverb

The tail, and nothing in front of it.

One feedback delay network, opened at the dense end of the axis this project is built on. The Delay is the same structure at the other end, identity matrix, lines independent, and walking **Density** is what moves between them (ADR-0028). So this is not "the reverb algorithm" as against "the delay algorithm". It is one algorithm with the knob turned up.

## Signal path

```text
 in L/R ─┬──────────────────────────────────────────────────── dry ──────────────────────────────────────┐
         │                                                                                               │ × (1 − Mix)
         └─► Input (Mono sums L+R) ─► Pre-delay ─► FDN ─► Gate ─► Wet HP ─► Wet LP ─► Ducking ─►(+)─► × Out Gain ─► Limiter ─► out
                                                    ▲  │   ▲                            ▲       × Mix
                                                    └──┘   └──────── key: dry ──────────┘
                                         Density, Size, Decay, Tone, Lines, Width,
                                         Low Decay, High Decay,
                                         the three modulators, Freeze
```

`dsp_core::Engine` with its early stage and both inserts closed, so this is the Lab's path with only the network fed.

- **Everything after the network is outside its loop.** The gate, the filters and the ducker shape what is heard and cannot change how long the tail lasts, which is why they are not substitutes for Tone.
- **The gate and the ducker listen to the dry**, not to the tail they act on. A gate keyed on the tail would only follow its decay and shorten it.
- **The limiter is last and has no knob here**; it runs at its default so the tail is caught before it clips.

## No early reflections, on purpose

There is no early-reflection stage here at all, and the Reverb exposes no amount of one.

A room's early pattern is this network walked *down* the density axis: at a low density the same structure is a handful of discrete arrivals rather than a wash, which is what the axis is for. A separate early stage would be a second way to make a sound the network already makes, and ADR-0029 is about exactly that: a mode needs a structural obstruction to earn itself, not convenience.

That was the argument before it was a measurement, and it is now both. Two lines in front of the tank, which is the stage the chain already runs, were measured against a room, a hall and a plate: the tank alone orders the three at gaps of 0.186 and 0.144 in early echo density, and adding the stage drops every one of them by about 0.29 and leaves the gaps at 0.219 and 0.128. It adds an early pattern without telling the three names apart, and mixing time separates them not at all. `../DEAD-ENDS.md` carries the table, the 20 ms floor on the time control's own band that only the plate is held by, and why moving that floor is not the cheap change it looks.

The full early section, with its own times, belongs to the Lab, which is the front end that shows the whole parameter set rather than a view of part of it. A tap layout is neither panel's: it is the Multitap's and the Mega's, written in the grid each draws (`../README.md`).

### What a conventional early section offers

The argument above says why there is no early stage. It does not answer the question a player arriving from a reverb that configures its early reflections explicitly is asking, which is for a pattern, and the answer differs part by part.

| What a conventional early section offers | Here |
| --- | --- |
| Pre-delay | `Pre-delay`, in the Reverb box, zero to half a second in front of the tank |
| An early level, and an early-to-late send | Not on this panel. `EarlyMixGroup` is that pair and the Lab draws it |
| Early only, tail silent | Not a position here. With no early stage, silencing the tail silences the plugin, which is the bypass the host already provides |
| Early diffusion and early damping | The network's input and per-line diffusion, both of them `Density`'s, and `Tone` for the loop's own colour |
| A pattern of several arrivals, each with its own time, level and pan | Not reachable |
| A room shape, or a menu of early patterns | Not reachable, and a menu of patterns is the mode ADR-0029 refuses |
| Size scaling the early pattern along with the tail | `Size` scales the line lengths, and the lines at a low density *are* the early pattern, so it already does |

Three facts, each written where it belongs, are why the two unreachable rows are unreachable.

The per-line primes, the diffuser delays derived from them, `loop_length`, the per-line gains and the matrix entries have no setter in any API, because setting one directly lets the network fall out of calibration. Per-line pan and per-line time are a tier above that, driven by the macros, and a per-line pan is silently lost if a macro runs after it. `../../README.md` is the three tiers and the hazard.

The matrix is generated from scatter and rings and never exposed element-wise, because element-wise control costs the losslessness guarantee (`dsp-core/src/fdn/README.md`).

And the plex region, three to eight lines at twenty to a hundred and fifty milliseconds with weak coupling, is real and is where early reflections live (ADR-0028). It is also **statistical**: dense, correct, and with no arrival anyone can name.

So the honest sentence, and the one worth having, is that this suite makes a statistically correct early cluster and cannot place a figure at a named time. **Expose the generators, not the elements** is the rule the whole control surface is built on, and a conventional early section is the elements.

## The controls

**Reverb** is the macro column. `Density` walks the axis; `Size` scales the line lengths; `Decay` is the tail length the preset asks for; `Tone` is the decay's colour, which floors at 7 kHz inside the loop because below that the tail throbs (`dsp-core/src/controls/README.md`). `Low Decay` and `High Decay` trim what Tone asks of each end, and the second may go under that floor.

`Lines` is one to sixteen. The topology is not a control here: it is locked to continuous scatter, the matrix being generated from two parameters and never exposed element-wise (`dsp-core/src/fdn/README.md`).

Rings, `Input Focus` and `Separation` left this panel with it, and they measure as a delay-end set: `--bin topology` finds echo density, mixing time and T60 flat across every ring count at sixteen lines, and focus measures as close to a level trade, 4.6 dB down at full and next to nothing at a quarter. The Lab keeps all four.

**Modulation** is three modulators and the picture of what they are doing. `Line Length` sweeps the read positions, which is the chorus a tail gets from movement. `Feedback Matrix` rotates the matrix itself, safe at any depth because the matrix is orthogonal throughout. `Input Spread` sweeps where the input enters, the same quantity `Input Focus` sets, which measures as a level trade held still and as movement swept: envelope spread goes from 20.8 % to 27.5 % at full depth and 0.3 Hz (`--bin distribution`). `Line Shape` is the waveform, skew, bias and jitter of the line sweep, none of which can cost losslessness, a line sweep moving a read position and never touching the matrix.

**Gate** and **Ducking** are the two dynamics boxes, in the order the chain runs them, both keyed on what arrives and acting on the wet. The gate's six are two rows: how far it shuts, then how fast. One knob is gate and expander both, 1:1 being the bypass and 20:1 indistinguishable from a hard gate, so there is no mode switch and no separate bypass (ADR-0029). **Output** is the blend, the input menu and the wet filters, outside every feedback loop, so moving them cannot change how long the tail lasts, which is what makes them not substitutes for the in-loop damping.

There is no limiter knob. A ceiling is a mastering control and a reverb is a send, so the Lab keeps it and this panel does not. The limiter still runs, held at its default, which means the tail is caught before it clips without a control saying it is your job to set that.

## Controls no preset here demonstrates

A control nothing demonstrates is a control nobody finds, and this menu is the only documentation of the parameter space a player of this panel reads. Asked of `param_map` rather than of `dsp_core::Settings`, the controls below are drawn here and reached by no preset on this menu. They are listed in `tests.rs` as `UNDEMONSTRATED`, checked both ways so the list shrinks as the gap is filled and cannot outlive it.

- **Low Decay** and **High Decay**. The Lab's `Overcast` is built on both, and it needs the early stage.
- **Ducking**, all four of it, and **Swell**. The panel draws a dynamics column and no reverb preset opens it. `Breathing Room` is the patch that would, and it is the Lab's, running both halves.
- **The LFO box's shape row on Matrix and Spread.** Every preset takes the sine those rows open on. Line's row is reached, by `Glassworks` and `Driftwood`, and Spread's depth and rate by `Undertow` and `Nebula`.

Two more are exempt rather than missing, and are a decision: **Lines (Max)** is a CPU ceiling and `params/late.rs` says so, and **Freeze** holds whatever is in the tank, so a preset recalled into an empty one would arrive silent.

## The presets, measured

They are volumes in a continuous space rather than points: a name is only earned if it measures differently from its neighbours (`--regions` is the check). Decay is per octave band, because a broadband figure hides the thing that makes a space sound like one (ADR-0023). Density is the mean normalised echo density over each window, in milliseconds; `mix` is the mixing time.

```text
  preset              asks  250Hz  500Hz   2kHz   8kHz   30-100  100-300  300-800     mix
  Ambience            0.30   0.38   0.32   0.30   0.25    0.553    0.865        -   172ms
  Room                0.80   0.98   0.90   0.79   0.56    0.712    0.905    0.993   322ms
  Chamber             1.50   1.83   1.71   1.52   1.02    0.770    1.008    1.002   122ms
  Plate               2.20   2.33   2.35   2.15   1.31    0.954    0.991    1.007   128ms
  Rich Plate          2.80   2.95   2.91   2.62   1.54    0.944    1.001    1.011    58ms
  Hall                2.60   3.32   2.90   2.49   1.67    0.650    0.997    1.007   108ms
  Cathedral           6.00   7.62   6.77   5.49   4.10    0.564    0.972    1.001   138ms
  Cloud              14.00  17.17  15.53  11.86   7.51    0.210    0.938    1.006   148ms
  Undertow            9.00  11.48   9.92   7.65   5.33    0.493    0.978    0.993   128ms
  Glassworks          4.00   4.15   4.08   3.59   2.02    0.901    1.008    1.002    72ms
  Driftwood           5.50   6.49   5.88   4.76   2.82    0.781    0.990    1.004   138ms
  Nebula             18.00  22.31  19.26  14.01   8.06        -    0.935    0.996   182ms
  Event Horizon      16.00  17.92  16.75  13.57   6.03        -    0.832    1.003   228ms
  Keyhole             1.10   1.26   1.28   1.08   0.73    0.955    0.999    1.008    68ms
  Gated Plate         1.90      -      -   0.24   0.23    0.953    0.956    0.906    62ms
```

Regenerate with `cargo run --release -p dsp-measure --bin presets`. A dash is "never crossed", not "not measured".

Parts of that table are worth reading rather than skimming.

**The decay asked for is not the decay at every band.** Every preset measures longer at 250 Hz than it asks for and shorter at 8 kHz, because the in-loop damping is what makes a tail sound like air rather than like a filter sweep. `Cathedral` asks for 6 s and runs 7.62 s at the bottom against 4.10 s at the top. That spread *is* the space.

**Density early is what separates a plate from a hall.** `Plate` reaches 0.954 in the first hundred milliseconds: a plate has no discrete early pattern, it is dense immediately, which is what a sheet of metal does. `Cathedral` is at 0.564 over the same window, a big room arrives in countable pieces first. The mixing time is one mode layout a row and moves with the layout, so read it from `--regions`, which averages five: 66 ms against 90. The two sit at nearly the same place on the Density knob; the difference is `Size`, and the table is how you can tell the knob is doing what the name says.

**`Rich Plate` is the PCM70's plate, and the plate is its neighbour on purpose.** It sits on Plate's coordinates and differs in what the hardware's version is known for: a longer tail and a slow chorus on the line lengths, which is the sweep's job here rather than a plate's ring. It stays dense from the start, 0.944 against Plate's 0.954. The hardware's plate also had two early taps, one a side, and they are left out: the argument above is that an early stage does not tell a plate from a hall, and two taps is less of one.

`Nebula` and `Event Horizon` never cross the threshold in the first window at all, which is the dash: at a decay of 16 seconds or more the first hundred milliseconds are still filling.

**`Gated Plate` is the row that does not fit the table, and that is the point of it.** It asks for 1.9 s and measures 0.23 to 0.24 s where a band fits at all, two of the four never fitting a straight line: the gate shuts across the wet output on the whole tail at once, so what is captured is not a decay and no T60 describes it. It is the only patch here whose figures are a statement about the gate rather than about the tank, and it is why the gate is a column on this panel at all. A tail with a gate across it is a named sound, it needs nothing in front of the tank to make it, and this is the panel it belongs on. The soft end of the same knob is the Lab's `Threshold`, so each panel drawing the group has a patch that moves all six of it.
