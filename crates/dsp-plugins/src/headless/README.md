# headless

Drawing a panel without a host, a window, or a GPU. `frame` and `FrontEnd::frame` run one real frame of the real layout against a bare `egui::Context`, which is enough to ask what a panel would draw and whether the font it needs is actually there. Not a mock of the editor: the layout that runs here is the one that ships, down to the widget, and what is stubbed is the host on the other side of it.

`host.rs` is the same idea for audio: `Rig` activates a front end against a stub host and runs its own `process`, for a benchmark or for a claim about the whole plugin. It opens no editor, so a figure taken through it is the cost with the panel closed.

## Decisions

### A frame a test can read, because nothing else could see the text

Nothing in this project could render a glyph, so every layout change was checked by arithmetic and by eye in a DAW. The tofu-box bug in ADR-0021 is what that cost: a correct layout with no text in it, found by dogfooding because no test could see it. This module closes that gap, and `cargo xtask render` is the same frame written to a PNG rather than asserted against.

Two obstructions had to go, and neither was in the layout itself. Each is recorded in the file that works around it: the `baseview::Frame` a live window owns in `lab.rs`, and the `GuiContext` the framework builds from the host in `gui.rs`.
