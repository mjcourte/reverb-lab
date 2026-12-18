# Lab

Every column at once. The widest view of the assembly there is: `Engine`'s whole range rather than a chain over part of the core, and all of `LabParams` rather than a cut of it.

It is the workbench, not a product: anything the suite can do is reachable here, and a control that earns a panel of its own usually appears here first. The suite's other front ends are each a cut of this parameter set, so a patch built here can be read as a recipe for which plugin actually wanted it.

Its host name is **The Lab** rather than `BitShop Lab`, because it is not one module among the others: ADR-0056.

The layout and the column widths are `../../editor/README.md`'s subject rather than this one's. The window is measured from the layout, as every other panel's is, and `cargo xtask render` draws it to `target/render/lab.png`.

There is no control list here. The Lab shows every control the other pages describe, so the page for whichever front end owns a control is where it is explained. What is specific to the Lab is that it holds nothing back: every group `Engine`'s resolve reads is one this panel registers and draws. The gate is the clearest case of why that matters, a gate being on no other panel here, so this is where it is drawn.

## Controls no preset here demonstrates

Eighteen of the controls this panel draws are reached by none of its ten presets, listed in `tests.rs` as `UNDEMONSTRATED` and checked both ways so the list shrinks as the gap is filled. **The list is longer here than on any other panel and that follows from what the Lab is**: it shows every control in the suite, and its own menu is the series path alone, a delay into a reverb. Most of the eighteen are a control some other panel owns and demonstrates in its own list, so what is missing is a Lab patch that makes the control the point, not a sound nobody can reach.

They fall in three groups. The delay's surface, which the Dual Delay and the tap panels demonstrate: Offset L, Sync, the two divisions, Delay Input, Cross-feed and Mod Stereo Phase. The line sweep's shape row and Input Spread's two, six controls that nothing in the suite demonstrates and that `../reverb/README.md` lists as well. And four that some other list does reach: Matrix Mod's depth and rate, which the Reverb's presets move, Width, which Keyhole is written to show, and Ring Separation, which `--bin topology` measures as flat across every ring count at sixteen lines. Input → Delay is the eighteenth and the odd one out, being a feed rather than a control over a sound: every preset here runs both halves, so every one of them leaves it where it opens.

Four are exempt rather than missing, and are a decision: the **channel menu** says what arrives, which is the host's question and not the patch's; the **two mutes** are monitoring, and `../../presets.rs` is why a preset that cleared them would break auditioning; and **Freeze** holds whatever is in the tank, so a preset recalled into an empty one would arrive silent.
