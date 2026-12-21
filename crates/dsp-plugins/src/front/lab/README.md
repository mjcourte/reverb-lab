# Lab

Every column at once. The widest view of the assembly there is: `Engine`'s whole range rather than a chain over part of the core, and all of `LabParams` rather than a cut of it.

It is the workbench, not a product: anything the suite can do is reachable here, and a control that earns a panel of its own usually appears here first. The suite's other front ends are each a cut of this parameter set, so a patch built here can be read as a recipe for which plugin actually wanted it.

Its host name is **BitShop The Lab**: `BitShop` so a host lists it with the suite, and the article because it is not one module among the others.

The layout and the column widths are `../../editor/README.md`'s subject rather than this one's. The window is measured from the layout, as every other panel's is, and `cargo xtask render` draws it to `target/render/lab.png`.

There is no control list here. The Lab shows every control the other pages describe, so the page for whichever front end owns a control is where it is explained. What is specific to the Lab is that it holds nothing back: every group `Engine`'s resolve reads is one this panel registers and draws. The gate is the clearest case of why that matters, a gate being on no other panel here, so this is where it is drawn.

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

The band across the top is what acts on the wet once it is summed: Output, Ducking and Gate, a row of cells each. The Medium closes it, being no wet stage, because it is the one other box as short as the band.

Under it are four columns, cut so they end near one height: the matrix over the Late LFO, the two engines over the reverb they can feed, the early and tremolo oscillators, and the pitch stage over the tremolo's bands. **The order is by what sits next to what, not by the signal.** A row per group of stages read in order and opened far taller than a screen; the matrix already says the order, so the columns keep each stage touching its own oscillator instead. The reverb is drawn wide and short, what is played in one row and what is set once under it, which is what lets it stand under the engines.

## Controls no preset here demonstrates

Controls this panel draws that none of its presets reach are listed in `tests.rs` as `UNDEMONSTRATED` and checked both ways, so the list shrinks as the gap is filled. Most of them are a control some other panel owns and demonstrates in its own list, so what is missing is a Lab patch that makes the control the point, not a sound nobody can reach.

They fall in three groups. **The tremolo's synced time**, its Sync and Division, which no preset here can move: a core preset is resolved settings, and a resolved time carries no division. The engines' Sync and Division left the list when the Mega's presets came onto this menu, because those are the Mega's panel values and not resolved settings. **The Late LFO's shape row** on Matrix and Spread, which nothing in the suite demonstrates and `../reverb/README.md` lists as well. And two on their own: Offset, which Lilt moves on engine B and is listed for A, the two engines sharing their control names and the list being of names; and Ring Separation, which `--bin topology` measures as flat across every ring count at sixteen lines. Line's Bias and Jitter, Matrix Mod's depth and rate, and Width left the list when the Reverb's presets came onto this menu.

Four are exempt rather than missing, and are a decision: the **channel menu** says what arrives, which is the host's question and not the patch's; the **two mutes** are monitoring, and `../../presets.rs` is why a preset that cleared them would break auditioning; and **Freeze** holds whatever is in the tank, so a preset recalled into an empty one would arrive silent.

## The other plugins' presets are on this menu too

After the Lab's own, each run under a heading that names its home. A preset still belongs to one list, where it is written and measured, and the Lab only offers the others' (mjcourte/reverb-lab#143). The condition is that the Lab plays every one of them exactly as its home does: `every_reverb_preset_plays_the_same_in_the_lab` and `every_mega_preset_plays_the_same_in_the_lab` load each into both real plugins and require the outputs to agree to the bit, tail included.

For the Reverb's that holds because the Reverb hides no setting its presets change, which `no_reverb_preset_needs_a_group_the_panel_hides` keeps true from the other side, and because a preset closes every stage it does not use.

The Mega's are not core presets but a table of the Mega's own controls, and the Mega is a chain over components rather than a view of the engine, so for them it is two implementations agreeing. A Mega preset closes what the Mega lacks, the reverb and the inserts, then writes its two engines, the medium and the sweep through the Mega's own writer, because the early stage is the same groups. Two things had to agree first. **Mono sums what the stages hear and nothing else**, so the dry at the output and the key for the gate and the ducker stay stereo, as the Mega's always did (`dsp_core`'s `instrument/README.md`). And **Out Gain is left where the player put it**, because the Mega's presets never write it, and writing 1.0 would not even keep 1.0: the gain range is skewed, and the host's trip through the normalized value lands one step under.

The run from the Mega is its whole menu, not only its own list: the Multitap's presets and the Mono Delay's come with it, each under its own home's heading. The Mega plays those exactly as their homes do (`front::mega::tests`), and `every_mega_preset_plays_the_same_in_the_lab` holds the Lab to the Mega for every entry on that menu, so the chain closes without a test per pair.

Promotion runs one way. Neither home can play what the Lab adds, so neither offers the Lab's.

## Concert Hall

The PCM70's hall, and the Lab's because its early reflections sum at the output **beside** the tank rather than feeding it, which needs the delay and the reverb at once with the send at zero. They are four taps on engine A with no feedback, each placed at its own time, level and side, so the cluster is a figure of independent arrivals as the hardware's was, and engine B is silent. Two things are knowingly short of the original: the bass multiplier and its crossover ride on Tone rather than being set apart from the top, and the taps hear the input before any diffusion where the hardware diffused first.

## The four that play the matrix

Each is a routing the delay and the reverb cannot say between them, and each makes one part of it the whole character of the sound.

- **Halo** feeds the tail the detuned voices and nothing else.
- **Lighthouse** takes the tail out through the tremolo, its two bands in opposition.
- **Motel** is wholly wet, so the dry's only way out is the tremolo, with the room beside it untouched.
- **Loom** plays both engines' grids with their cross sends, the voices feeding the repeats and the tremolo cutting them. It is the one preset that plays both grids whole.
