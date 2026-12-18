# Lab

Every column at once. The widest view of the assembly there is: `Engine`'s whole range rather than a chain over part of the core, and all of `LabParams` rather than a cut of it.

It is the workbench, not a product: anything the suite can do is reachable here, and a control that earns a panel of its own usually appears here first. The suite's other front ends are each a cut of this parameter set, so a patch built here can be read as a recipe for which plugin actually wanted it.

Its host name is **The Lab** rather than `BitShop Lab`, because it is not one module among the others: ADR-0056.

The layout and the column widths are `../../editor/README.md`'s subject rather than this one's. The window is measured from the layout, as every other panel's is, and `cargo xtask render` draws it to `target/render/lab.png`.

There is no control list here. The Lab shows every control the other pages describe, so the page for whichever front end owns a control is where it is explained. What is specific to the Lab is that it holds nothing back: every group `Engine`'s resolve reads is one this panel registers and draws. The gate is the clearest case of why that matters, a gate being on no other panel here, so this is where it is drawn.

## The early reflections are the Mega's two tap engines

The early stage is two `TapEngine`s, A and B, with one medium and one sweep between them, drawn with the Mega's own boxes from `../../editor/taps.rs`. The argument is the Mega's and lives in `../README.md`: two engines with a time each, and what a line does to its repeats shared. A dual delay with a time a side is the special case of one tap a side, hard left and hard right.

**The old early ids are gone.** The engines nest with the Mega's prefixes `a` and `b`, and the medium and the sweep with `e`, so no id that meant something on the dual delay means something else now. A saved Lab session opens its early section at defaults. The Lab is the workbench and not a product, so that was the cheaper side of the trade than a second id scheme kept alive for its sake.

**The presets were re-cut onto the pair, not re-voiced.** `dsp_core::instrument::presets` splits each one into a side per engine, at half level each, which is the dual delay sample for sample in time, offset, feedback, damping and medium. A sweep with a stereo phase does not survive exactly, and that page says why; the presets that sweep were measured again with `--bin presets`. They write back as typed times with sync off, because a resolved preset cannot say whether a time was a beat.

The Reverb holds no early group at all: its early feed resolves to nothing, so it carries no smoothers that would sleep.

## Controls no preset here demonstrates

Controls this panel draws that none of its presets reach are listed in `tests.rs` as `UNDEMONSTRATED` and checked both ways, so the list shrinks as the gap is filled. **The list is longer here than on any other panel and that follows from what the Lab is**: it shows every control in the suite, and its own menu is the delay and the reverb together, in series or side by side. Most of them are a control some other panel owns and demonstrates in its own list, so what is missing is a Lab patch that makes the control the point, not a sound nobody can reach.

They fall in four groups. **The tap grid and its cross sends**, which every preset but one leaves at one tap a side because the presets were written for a dual delay. `Concert Hall` plays engine A's grid, and the tap names stay listed because engine B leaves them where they open. The engine's line controls, Sync, Division, Offset and Diffusion, with the sweep's Bias and Jitter and Delay Input, which the Mega and the Multitap demonstrate. The two engines share their control names and the list is of names, so a name is on it when either engine leaves that control where it opens: Lilt offsets engine B, and Offset is listed for A. The Late LFO's shape row on Matrix and Spread, which nothing in the suite demonstrates and that `../reverb/README.md` lists as well, and Line's Bias and Jitter, which the Reverb's `Driftwood` moves where `Shatter` here moves only Shape and Skew. And some that another list does reach: Matrix Mod's depth and rate, which the Reverb's presets move, Width, which Keyhole is written to show, and Ring Separation, which `--bin topology` measures as flat across every ring count at sixteen lines. Input -> Delay is the odd one out, being a feed rather than a control over a sound: every preset here runs both halves, so every one of them leaves it where it opens.

Four are exempt rather than missing, and are a decision: the **channel menu** says what arrives, which is the host's question and not the patch's; the **two mutes** are monitoring, and `../../presets.rs` is why a preset that cleared them would break auditioning; and **Freeze** holds whatever is in the tank, so a preset recalled into an empty one would arrive silent.

## Concert Hall

The PCM70's hall, and the Lab's because its early reflections sum at the output **beside** the tank rather than feeding it, which needs the delay and the reverb at once with the send at zero. They are four taps on engine A with no feedback, each placed at its own time, level and side, so the cluster is a figure of independent arrivals as the hardware's was, and engine B is silent. Two things are knowingly short of the original: the bass multiplier and its crossover ride on Tone rather than being set apart from the top, and the taps hear the input before any diffusion where the hardware diffused first.
