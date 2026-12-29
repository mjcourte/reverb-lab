# Lab

Every column at once. The widest view of the assembly there is: `Engine`'s whole range rather than a chain over part of the core, and all of `LabParams` rather than a cut of it.

It is the workbench, not a product: anything the suite can do is reachable here, and a control that earns a panel of its own usually appears here first. The suite's other front ends are each a cut of this parameter set, so a patch built here can be read as a recipe for which plugin actually wanted it.

Its host name is **BitShop The Lab**: `BitShop` so a host lists it with the suite, and the article because it is not one module among the others.

The layout and the column widths are `../../editor/README.md`'s subject rather than this one's. The window is measured from the layout, as every other panel's is, and `cargo xtask render` draws it to `target/render/lab.png`.

There is no control list here. The Lab shows every control the other pages describe, so the page for whichever front end owns a control is where it is explained. What is specific to the Lab is that it holds nothing back: every group `Engine`'s resolve reads is one this panel registers and draws. The gate is the clearest case of why that matters, a gate being on no other panel here, so this is where it is drawn.

## Signal path

```text
 ┌───────────────────────────────────────────────── dry × In→Out ──────────────────────────────────────────┐
 │                                                                                                         │
 in L/R ─► Mono? ─► In ─► Pitch ─► Early (A + B) ─► Late (Pre-delay ─► Drive ─► FDN ─► pickup) ─► Tremolo  │
                     │       │            │                     │                                    │     │ × (1 − Mix)
                     └───────┴── a feed from each stage into every stage to its right, and to Out ───┘     │
                                            │                                                              │
                                            ▼                                                              ▼
                     Σ stage × its Level ─► Gate ─► Wet HP ─► Wet LP ─► Ducking ─► × Mix ─────────────────►(+)─► × Out Gain ─► Mono out? ─► Limiter ─► out
                                             ▲                            ▲
                                             └───────── key: dry ─────────┘
```

The whole of `dsp_core::Engine`, and every other engine-backed panel is this with stages closed. The feeds are the Routing tab's triangle, one knob a feed, and they only run left to right:

```text
    pitch  = in * in_to_pitch
    delay  = in * in_to_delay  + pitch * pitch_to_delay
    reverb = in * in_to_reverb + pitch * pitch_to_reverb + delay * send
    trem   = in * in_to_trem   + pitch * pitch_to_trem   + delay * delay_to_trem + reverb * late_to_trem
```

- **Mono sums only what the stages hear.** The dry at the output, and the key for the gate and the ducker, stay as they arrived.
- **An insert nobody feeds is not run.** Pitch and Tremolo are stepped over once their feeds have been at zero long enough for their tails to leave.
- **The early pair is balanced into one wet** before anything reads it, so the Send to the reverb and Delay Level hear the same thing.
- **Late carries the Cascade's loop and the Voicing's voices**, in the Lengthen and Voices boxes under Late Reflections. Both are off as the panel opens, and off the network plays as it did before either existed. The voices have no Pan, because the network places a held sine by its pitch; Width and the Spread LFO move them. `dsp-core/src/instrument/README.md` has why they are controls of Late and not stages.
- `dsp-core/src/instrument/README.md` has the order's reasons and the bound that keeps every feed up at once finite.

## The early reflections are the Mega's two tap engines

The early stage is two `TapEngine`s, A and B, with one medium and one sweep between them, drawn with the Mega's own boxes from `../../editor/taps.rs`. The argument is the Mega's and lives in `../README.md`: two engines with a time each, and what a line does to its repeats shared. A dual delay with a time a side is the special case of one tap a side, hard left and hard right.

**The old early ids are gone.** The engines nest with the Mega's prefixes `a` and `b`, and the medium and the sweep with `e`, so no id that meant something on the dual delay means something else now. A saved Lab session opens its early section at defaults. The Lab is the workbench and not a product, so that was the cheaper side of the trade than a second id scheme kept alive for its sake.

**The presets were re-cut onto the pair, not re-voiced.** `dsp_core::instrument::presets` splits each one into a side per engine, at half level each, which is the dual delay sample for sample in time, offset, feedback, damping and medium. A sweep with a stereo phase does not survive exactly, and that page says why; the presets that sweep were measured again with `--bin presets`. They write back as typed times with sync off, because a resolved preset cannot say whether a time was a beat.

The Reverb holds no early group at all: its early feed resolves to nothing, so it carries no smoothers that would sleep.

## The matrix is a triangle, and the inserts sit at its two ends

Four stages in one order, micropitch, early, late, tremolo, and a level from each into every one after it and out. The Signal path box draws all of it as one `knob_grid`: the columns are where a feed leaves, the rows where it arrives, and a cell reads across its two edges, "In" and "-> Late". The empty corner is the feeds that would run backwards, which the core has none of (`dsp-core/src/instrument/README.md`). A triangle and not a row of knobs, because a row has to name both ends of every feed in every cell and the triangle names each end once.

**Early Input is in the corner the triangle leaves and is not part of the grid.** It is set half a row off every label and carries its own name, which no cell does. It shapes what the Early row adds up to and is no feed, so a cell for it would be the one that does not mean what its edges say.

**An insert needs both its ends up.** Every cell that feeds or leaves one opens at zero, so a saved session that carries none of their ids opens as it was saved, and turning up Tremolo's own controls is silent until something is fed to it. A player meets that as a knob that does nothing, which is the cost of the matrix being the whole routing and not a second switch beside it.

**The host's list says Delay and Reverb where the grid says Early and Late.** The names that shipped are the stages' own, and a list with no grid beside it has to say which.

**The Lab's tremolo has no medium.** The Tremolo plugin puts an amplifier after its cycle. Here the one Medium is the delays', and a second would be two sets of the same pills deciding two different things.

The inserts are drawn by the same code as their own plugins, `../../editor/tremolo.rs` and `../../editor/micropitch.rs`, so a panel differs only in what it puts around them. They nest with the prefixes `t` and `p`, and the nine cells they brought are `InsertFeedGroup`, apart from the older feeds because the Reverb holds those.

## Where the panel puts things

**Tabs, one a stage, because the stages had outgrown one screen.** The panel opened 1065 tall with every stage on it, against a limit of 1080, and more stages are coming (mjcourte/reverb-lab#164). The cut falls between stages and never inside one, because `../DEAD-ENDS.md` closed hiding the Mega's second engine behind a tab: a tab must not hide half of something whose point is the relationship between the halves. So the tabs are Routing, Pitch, Early, Late, Tremolo and Dynamics, in the order the signal meets them. Each stage keeps its oscillator beside it, and the two engines share the Early tab, one over the other.

**What is heard whichever tab is open stays above the tabs.** The title row, and the Output box with its Balance: these act on the summed wet, and are set while listening to the whole plugin. The tab bar stands beside Output, in its own box titled Stages, in the width Output leaves.

**A tab is lit while its stage is heard**, which is a dot under it: the stage is reached from the input by feeds above zero, and passes on to the output. `stages_in_path` reads the same `feed` the matrix turns, so the dot and the matrix cannot disagree. A tab therefore hides a stage's controls but never that it is sounding. Routing carries no dot, being no stage. Dynamics is always in the path, so its dot says instead that the gate or the ducker is touching the signal: `dynamics_engaged` reads the same off positions the core bypasses at, the gate at 1:1 and the ducker with no duck and no swell, and a gate with no range counts as off because it cuts nothing.

**The open tab is a view, not a parameter**: saved with the session under `labtab`, as the tap panels' unit toggle is, and out of the host's reach. A saved index this build does not have opens Routing.

**Every tab is laid out every frame and only the open one is seen**, the rest hidden and disabled, so the area is the tallest tab and the window does not move when a tab is chosen. The cost is no more than the single panel had, which laid out everything every frame. `cargo xtask render lab` draws each tab beside `lab.png`, as `lab-<tab>.png`.

## Controls no preset here demonstrates

Controls this panel draws that none of its presets reach are listed in `tests.rs` as `UNDEMONSTRATED` and checked both ways, so the list shrinks as the gap is filled. Most of them are a control some other panel owns and demonstrates in its own list, so what is missing is a Lab patch that makes the control the point, not a sound nobody can reach.

They fall in three groups. **The tremolo's synced time**, its Sync and Division, which no preset here can move: a core preset is resolved settings, and a resolved time carries no division. The engines' Sync and Division left the list when the Mega's presets came onto this menu, because those are the Mega's panel values and not resolved settings. **The Late LFO's shape row** on Matrix and Spread, which nothing in the suite demonstrates and `../reverb/README.md` lists as well. And two on their own: Offset, which Lilt moves on engine B and is listed for A, the two engines sharing their control names and the list being of names; and Ring Separation, which `--bin topology` measures as flat across every ring count at sixteen lines. Line's Bias and Jitter, Matrix Mod's depth and rate, and Width left the list when the Reverb's presets came onto this menu.

Four are exempt rather than missing, and are a decision: the **channel menu** says what arrives, which is the host's question and not the patch's; the **two mutes** are monitoring, and `../../presets.rs` is why a preset that cleared them would break auditioning; and **Freeze** holds whatever is in the tank, so a preset recalled into an empty one would arrive silent.

## The other plugins' presets are on this menu too

After the Lab's own, each run under a heading that names its home. A preset still belongs to one list, where it is written and measured, and the Lab only offers the others' (mjcourte/reverb-lab#143). The condition is that the Lab plays every one of them exactly as its home does: `every_reverb_preset_plays_the_same_in_the_lab` and `every_mega_preset_plays_the_same_in_the_lab` load each into both real plugins and require the outputs to agree to the bit, tail included.

For the Reverb's that holds because the Reverb hides no setting its presets change, which `no_reverb_preset_needs_a_group_the_panel_hides` keeps true from the other side, and because a preset closes every stage it does not use.

The Mega's are not core presets but a table of the Mega's own controls, and the Mega is a chain over components rather than a view of the engine, so for them it is two implementations agreeing. A Mega preset closes what the Mega lacks, the reverb and the inserts, then writes its two engines, the medium and the sweep through the Mega's own writer, because the early stage is the same groups. Two things had to agree first. **Mono sums only what the stages hear**, so the dry at the output and the key for the gate and the ducker stay stereo, as the Mega's always did (`dsp_core`'s `instrument/README.md`). And **Out Gain is left where the player put it**, because the Mega's presets never write it, and writing 1.0 would not even keep 1.0: the gain range is skewed, and the host's trip through the normalized value lands one step under.

The run from the Mega is its whole menu, not only its own list: the Multitap's presets and the Mono Delay's come with it, each under its own home's heading. The Mega plays those exactly as their homes do (`front::mega::tests`), and `every_mega_preset_plays_the_same_in_the_lab` holds the Lab to the Mega for every entry on that menu, so the chain closes without a test per pair.

Promotion runs one way. Neither home can play what the Lab adds, so neither offers the Lab's.

## Concert Hall

The PCM70's hall, and the Lab's because its early reflections sum at the output **beside** the tank rather than feeding it, which needs the delay and the reverb at once with the send at zero. They are four taps on engine A with no feedback, each placed at its own time, level and side, so the cluster is a figure of independent arrivals as the hardware's was, and engine B is silent. Two things are knowingly short of the original: the bass crossover rides on Tone rather than being set apart from the top, and the taps hear the input before any diffusion where the hardware diffused first.

## Overcast

The Lab's because its bloom is the early stage heard **only** through the network: both engines go into the send and neither to the output, which is Concert Hall's routing the other way round. The direct feed is held down and the taps bring the rest in behind it, so the level is still rising after the first arrivals. It was fitted to recordings of a hardware reverb, which is where its width past full and its decay, short at both ends, come from. [`docs/experiments/cloud-reverb/`](../../../../../docs/experiments/cloud-reverb/) has the figures and what it falls short of.

## The four that play the matrix

Each is a routing the delay and the reverb cannot say between them, and each makes one part of it the whole character of the sound.

- **Halo** feeds the tail only the detuned voices.
- **Lighthouse** takes the tail out through the tremolo, its two bands in opposition.
- **Motel** is wholly wet, so the dry's only way out is the tremolo, with the room beside it untouched.
- **Loom** plays both engines' grids with their cross sends, the voices feeding the repeats and the tremolo cutting them. It is the one preset that plays both grids whole.
