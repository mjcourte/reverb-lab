# editor: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### A layout crate instead of the two containers written here

**The idea.** Flex or grid layout is a solved problem; take `egui_flex`, `egui_taffy` or similar off the shelf rather than writing the arrangement by hand.

**Why it is closed.** Nothing here is a layout engine. What the panels needed, measured across the twelve of them, was a row of boxes that ends level and a run of knobs centred under a picture: `layout.rs` is sixty lines over `horizontal_top`, `horizontal` and `add_space`, all of which egui already has. A flex engine would arrive with a second sizing model beside the knob cell, and the trap the `egui_knob` entry below records applies here too, a crate named for a widget being a different crate at a different egui version.

**The general lesson.** Count what the duplication actually is before reaching for a dependency to remove it. Nine declarations of one gap and four spellings of one arithmetic are a missing constant, not a missing layout engine.

### Stating each section's size in knob cells instead of measuring it

**The idea.** Extend what the Lab once did: give every section a declared footprint in cells, the Lab's row counts generalised, and size a row from the declared numbers with no second pass.

**Why it is closed.** The Lab could count only because its multi-row selectors were drop-downs, and it stopped counting when its Medium became pills. The front ends keep theirs as wrapped grids of `selectable_label`, which break on the width of each variant's text; thirteen note divisions come to five rows and six topologies to four, and a declared count would be a second number to keep in step with the first. `headless::FrontEnd::measured_size` had already closed this question for the window size, in the same words: measured rather than added up.

**The general lesson.** A model of a layout is only cheaper than the layout where the layout cannot surprise you. Text decides these widths, so it can.

### `egui_knob` instead of a knob written here

**The idea.** A knob is a solved widget; take one off the shelf.

**Why it is closed.** Two facts, both checked rather than assumed: 0.6.5 declares `rust-version` 1.95 against this workspace's 1.80, so cargo will not take it, and the version that does resolve, 0.4.0, depends on `egui ^0.35` where the editor is on 0.37. **A crate named for a widget is a different crate at a different egui version**, which is the trap the `egui` dependency comment in `Cargo.toml` already records for `default_fonts`.

Neither is fatal alone, a `rust-version` bump being a decision available to us. What settles it is that the bar is `ParamSlider`'s gestures and none of that is drawing: a generic knob hands back an `f32`, and the gesture plumbing would have been written here anyway.

### Keeping the photographs and redrawing them when the layout grows

**The idea.** The finishes exist; commission the next size.

**Why it is closed.** It makes every layout change wait on an art change, and the art it was waiting on does not exist. With the artwork authoritative, grouping the modules into their parent panels put the tallest column at 774 points against 703 available with nothing wrong with the layout, and the only remedy left was to redraw a picture.

### Scaling or cropping a single large ground

**The idea.** Draw one big picture and take the window out of it.

**Why it is closed.** It answers a question generating the field answers better: if the picture can be computed at the right size there is nothing to scale, and scaling softens every detail differently at every size.

### Letting the columns scroll instead of growing the window

**The idea.** The scroll area is already there.

**Why it is closed.** It is still there and still honest at small sizes, but a plugin whose controls are below the fold *at its own opening size* is a plugin that looks broken.

### Generating the background at run time rather than baking it in

**The idea.** It would make the size genuinely dynamic and drop about 6 MB from the bundle.

**Why it is closed.** The editor would compute a megapixel of blurred noise while a host waits for a window, and a generated ground that differs between sessions is a finish nobody chose. Baking keeps the picture a reviewable artefact in git.

### A parameter per meter reading, hidden from the host

**The idea.** The machinery exists; the Reverb already holds parameters the host cannot see.

**Why it is closed.** Held parameters are still saved with the patch and still carry a default that means something. A meter has no default worth storing, and the next person to read `param_map` would have to be told that two of its entries are not settings.

### Meter ballistics in the widget

**The idea.** The fall rate looks like a drawing decision, and the drawing is in the widget.

**Why it is closed.** A fall per frame reports the display rather than the signal (`README.md`), and it puts the only moving thing on the panel on the wrong side of the audio/editor line, where no test can reach it without a window.

### A ring buffer of samples drawn as a waveform

**The idea.** Real metering wants real history.

**Why it is closed.** A real option, and what a full metering section would want, but more mechanism than two bars justify: a lock-free queue, a size that trades latency against memory, and a drawing budget per frame, against two atomics that cost one store a block.

## Retracted

### A polyline of identical points rasterises as a filled square

`egui::Shape::line` takes a normal from each segment; a polyline whose points are all identical has zero-length segments, the normals come out NaN, and the shape rasterises as a filled square over the whole widget. **Every knob sitting at its minimum drew as a black box.** The layout was right, the arithmetic was right, and the only symptom was in the pixels, which the headless render is what made visible at all. `no_shape_tessellates_to_a_non_finite_vertex` now walks every vertex in the frame, and it fails when the guard is removed.

### The height model fails permissively, which is worse than not failing

With the window following the layout, `the_layout_fits_the_artwork` is the only automated thing between a layout change and a clipped panel, and it is optimistic. At 1672x1020 it passed while the render still clipped a toggle row off the delay column, so it under-counts that column by about a row. 1080 clears it, but **a guard that fails permissively is worse than none, because it gets trusted.**

### The spacebar fix that only ever worked on one platform

Reported from Reaper: the editor swallows the transport's spacebar where every other plugin passes it through. The diagnosis at the time was egui's, a clicked widget keeps focus, `egui_wants_keyboard_input()` answers from whether *any* widget holds focus, so one click anywhere took the key until the window closed. `release_the_keyboard` surrenders focus at the end of every frame unless a value is being typed, three tests pin it, and the report was treated as closed.

**It was not closed.** Dogfooding found the spacebar still gone, in *all* of the plugins, which is the shape of a result that says the mechanism was never the one in play.

Reading down from the host: the VST3 `onKeyDown` path is not it, `on_virtual_key_from_host` in `nice-plug-egui` returning `false` unconditionally with a `// TODO`, so the host keeps the key. The key that reaches the editor arrives from the OS instead, through baseview's Windows message hook. That hook grabs any keyboard message addressed to one of its windows, calls the window procedure, **discards what it returns**, and blanks the message so nothing downstream sees it:

```rust
let _ = wnd_proc::<BaseviewWindow>(msg.hwnd, msg.message, msg.wParam, msg.lParam);
return true;
```

and in the procedure itself:

```rust
if let Some(event) = opt_event {
    window_bv.handle_event(Event::Keyboard(event));   // the EventStatus goes nowhere
}
```

`egui-baseview` computes that status with care, consults `egui_wants_keyboard_input()` to build it, and comments that this is what lets DAW shortcuts through. On Windows nobody reads it. The macOS backend binds it (`let status = Self::trigger_event(...)`), so the fix works there and has always been dead on Windows. `Frame::set_key_capture(KeyCapture::IgnoreAll)` is discarded by the same line, so the knob the library offers for exactly this does not reach either.

Two things worth keeping. **A fix needs to be verified at the layer that was failing**, not at the layer the explanation named: three tests passed, they were testing a return value that is correct and unread, and no test of ours could have caught it because the discard is in a dependency. And **a plausible mechanism that fits the symptom is not the mechanism**, egui really does keep focus after a click, and that really would swallow the spacebar if anything downstream were listening.

What remains is a choice rather than a fix, because the lever is in a dependency: honour the status in a patched baseview, or stop the window taking Win32 focus so the message is never addressed to it. Neither is a line of ours to change.

### The measurement that kept being wrong

Every layout change in one piece of work broke `the_column_counts_match_the_layout`, and every time the count the test derived from the source was right and the one written by hand was wrong. Six rows in a column that had five. Five knob rows where four were modelled. **When a model and a count disagree, the count is usually right, and a model that cannot be checked against one is a guess with a number on it.**

The same thing happened a level up. Three band panels were given hand-computed widths, five knobs and two gaps and a monitor label and two buttons, and the sum came out 92 points short of what egui laid out. Rather than find the missing 92, those panels shrink-wrap and the width test skips them: a sum maintained by hand against a layout is a sum that will be wrong again on the next edit.
