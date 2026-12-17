# editor

The panels, and the widgets they are drawn from. `mod.rs` is layout — what the panels are,
how wide a column is, and the height model that has to agree with both. `knob`, `meter`,
`scope`, `sweep` and `userbank` are the widgets, each with its own geometry and no stake in
the layout.

Four primitives, and which one a parameter gets is a rule nothing enforces:

| Primitive | For |
| --- | --- |
| `knob` | every continuous parameter, without exception |
| `toggle` | a switch, for bools: two states should not look like a range |
| `choice` | segmented buttons, for enums with exactly **two** options |
| `dropdown` | a combo box, for three or more: one row at any count, where segmented buttons wrap |

All of them make the host's begin/set/end gesture calls, so automation records every
control, painted or not.

## Decisions

### The knob is written here, and the wheel turns it without a click

A knob as a sixth primitive was asked for, pointing at `egui_knob` rather than writing one.
Two facts decided it, both checked rather than assumed: `egui_knob` 0.6.5 declares
`rust-version` 1.95 against this workspace's 1.80, so cargo will not take it; and the version
that does resolve, 0.4.0, depends on `egui ^0.35` where the editor is on 0.37. **A crate named
for a widget is a different crate at a different egui version**, which is the trap the `egui`
dependency comment in `Cargo.toml` already records for `default_fonts`.

Neither is fatal on its own — a `rust-version` bump is a decision available to us. What
settles it is what a crate could have supplied. The bar is `ParamSlider`'s gestures: begin,
set and end around every change, reset, fine adjustment, and typing a value. **None of that is
drawing.** A generic knob widget hands back an `f32`; the gesture plumbing, the `ParamSetter`
calls and the entry buffer would have been written here anyway. The arc is about twenty lines.

The wheel turns the knob under the pointer without clicking it first, and the drag is
vertical. Both go through one `knob_step`, so the two gestures cannot drift apart, and the
clamp lives there rather than in each caller. A wheel notch is wrapped in its own begin/end
pair rather than being treated as the middle of a drag: a host records a parameter change
between a begin and an end, and a stream of sets with no end is a gesture that never finishes,
which automation reads as one long drag or as nothing. The wheel delta is zeroed once
consumed — without that the `ScrollArea` around the columns takes it as well, and the panel
slides while the knob turns.

The editor owns a widget, which is more to maintain than a dependency would have been. In
exchange it owns the gestures, which are the part that matters and the part no dependency was
going to provide.

### Every continuous control is a knob, and the panel shows only what is live

With the knob available, the question was where to use it. Using it for five controls and
leaving everything else a slider would have meant two visual languages for the same kind of
thing — a continuous value — with nothing but history to say which control got which.

Measuring it settled a second question. A `ParamSlider` row is 378 points wide and 22 tall; a
knob cell is 78 by 108. A knob is five times the area per control, so converting everything
should have made the editor far taller. **It did not, because a row wastes its width:** three
knobs fit across where one slider went, and four columns fit in a 1672-point window where
three had been drawn with 450 points of it empty.

So every continuous parameter is a knob. The `row` primitive was deleted rather than left
unused, and with it the last use of `nice_plug_egui::widgets` — the editor draws all of its own
controls.

Three things follow from the knob being small, and each is a rule rather than a one-off.

**A knob states its own ends.** They are formatted by calling the parameter's own
`normalized_value_to_string` at 0 and 1, never read off a `FloatRange`. That is what makes a
dynamic end work: the delay times are a plain 0..1 parameter whose formatter runs the value
through `DelayRange`, so the ends follow the Range drop-down from `0.1–20` to `100–2000`
without the editor knowing that `DelayRange` exists.

**A cell shows whichever parameter is live.** `process` picks the delay time from either the
Time parameters or the Div ones, and the other pair then contributes nothing at all. A panel
showing both shows two controls that do not reach the audio, which is worse than not showing
them: turning one does nothing and says nothing about why. This is not the kind of mode
ADR-0029 refuses — that rule is about the signal path, where a second structure has to earn
itself. Here there is one structure, one live parameter, and a cell that shows which. The
obstruction is already in the code; the editor was simply not reflecting it.

**A target is named once.** Six knobs reading Delay Depth, Delay Rate, Reverb Depth, Reverb
Rate, Matrix Depth and Matrix Rate repeat the target three times and the quantity twice, and
at 78 points it is the repeated half that survives truncation. Captioned, they read Depth and
Rate under a heading that says what they modulate. A caption costs a line and saves more: a
group wraps as a unit, so three pairs fit two per row where six loose knobs wrapped
four-and-two.

`the_layout_fits_the_artwork` asserts that the tallest column fits in what the chrome, the
band and the region map leave, so a section moved between columns cannot quietly push a row
behind the map. Making that test honest is what forced the last three layout changes: a band
at the top for the output chain, Channel Mode into the title row, and the four delay toggles
paired two to a row. The height model grew a third count — captioned rows are taller than
plain ones — and `the_column_counts_match_the_layout` reads all three back out of `mod.rs`.
**That test caught a miscount on every single layout change in that work**, which is the
argument for counting from the source rather than by hand.

Hiding an inert control is one answer and does not generalise. It works here because there is
another control to show in the same place. Where a control is inert with nothing to replace it
— the right-hand side in mono, Ring Separation at one ring — the choice is still disable or
hide, and that is still open.

### The background is generated, so the layout decides the window's size

**The background is generated, and the layout asks for the size it needs.**
`cargo xtask background [WIDTHxHEIGHT] [seed]` writes both finishes into
`crates/dsp-plugins/res/`, and `assets::SIZE` is edited to match. The generator lives in the
`background` module, beside the encoder it uses; xtask only writes files.

The earlier decision inverted the relationship: the artwork became the window, `assets::SIZE`
became the size of the two background files, and the computed figure changed job from deciding
the size to asserting that the layout fitted inside it. That was right for the reason it gave
— a photograph in a window of some other size is either scaled, which softens every detail it
was drawn sharp for and softens it differently at every size, or leaves part of the window
uncovered.

**The premise changed, and the decision follows the premise.** The grounds that reasoning was
protecting are a ticket, not a thing that exists; what exists is two files of dark noise.
Meanwhile the layout moves every few days, and with the artwork authoritative, every move is
pressed against a fixed ceiling. Grouping the modules into their parent panels put the tallest
column at 774 points against 703 available. **Nothing was wrong with the layout.** The only
remedy left was to redraw a picture, which is a sentence that explains why the editor had been
laid out around the ceiling rather than around what the controls wanted. A background that is
computed has no such ceiling, because its size is an argument.

The picture is **two bits — four grey levels and no more**, weighted **1:2:3:4 from lightest
to darkest**, so four tenths of the pixels carry the darkest level and one tenth the lightest.
That weighting is what makes it read as a dark panel rather than as neutral grain, and it is
the whole of the art direction. Two details are load-bearing and neither is obvious.

**The field is blurred before it is quantised.** White noise cut into four levels looks like
television static. Blurring first makes neighbouring pixels agree more often than chance, which
is what reads as grain rather than as noise. Neighbouring pixels agree **0.581** of the time,
where four levels drawn independently at these weights would agree with probability `sum(w²)`
= **0.300**. The test sets its bar between the two and is mutation-checked at blur radius 0,
where the blur becomes the identity and the figure falls to 0.300 — so the test fails when the
clustering goes away, which is the only thing standing between grain and static.

**The cut points are quantiles of the actual field, not fixed thresholds.** Blurring pulls a
uniform field towards its mean, so a fixed cut at 0.1 claims far fewer than a tenth of the
pixels. Taking the cuts from a sorted copy of the field makes the 1:2:3:4 weighting exact
rather than approximate, at whatever blur radius.

Three things the earlier decision settled still hold, unchanged: `assets::SIZE` is a claim
written down and checked against the files rather than measured from them, both files are baked
in with `include_bytes!` because a plugin has no reliable working directory, and
`the_layout_fits_the_artwork` still fails the suite when a layout outgrows its window. Only the
direction of the constraint is reversed.

Four alternatives were rejected. **Keeping the photographs and redrawing them when the layout
grows** makes every layout change wait on an art change, and the art it was waiting on does not
exist. **Scaling or cropping a single large ground** answers a question that generating the
field answers better: if the picture can be computed at the right size, there is nothing to
scale. **Letting the columns scroll instead of growing the window** — the scroll area is still
there and still honest at small sizes, but a plugin whose controls are below the fold at its own
opening size is a plugin that looks broken. **Generating at run time rather than baking the
files in** was tempting, since it would make the size genuinely dynamic and drop about 6 MB from
the bundle; rejected because the editor would then compute a megapixel of blurred noise while a
host waits for a window, and because a generated ground that differs between sessions is a
finish nobody chose. Baking keeps the picture a reviewable artefact in git.

Three consequences are worth carrying forward.

**The photographic reasoning returns intact if a photographic ground does.** Nothing here shows
it was wrong; it was right about photographs, and this is about not having any. Should the
finishes arrive as compositions with light in particular places, they cannot be generated by
this scheme, and the constraint goes back the way it was. That is a premise to re-examine, not
a decision to re-argue.

**Four grey levels bought almost nothing on disk.** The two finishes came to 6,154,936 bytes as
photographs and come to 6,071,521 as noise — 1.4 % less, for a canvas with 15 % more pixels in
it. Both are now within 400 bytes of each other, which is the giveaway: they are one field
under two palettes, so they compress identically, and what the encoder is storing is the noise
and not the colours. PNG's filters predict a pixel from its neighbours and high-frequency noise
is the case they cannot help with, so writing four levels as RGBA 8-bit spends 32 bits a pixel
on two bits of information. A palette-indexed PNG is exactly the remedy — `png::BitDepth::Two`
with a four-entry palette should take roughly an order of magnitude off — but `raster::encode_png`
hardcodes RGBA 8-bit because that is what the editor render needs, so this wants a second
encoder path rather than a flag, and it has not been done. **Until it is, the bundle carries
about 6 MB of baked noise.**

**Regenerating changes every pixel.** The seed is an argument and defaults to 7; a different
seed is a different background, so a regeneration meant to change only the size will change the
grain too unless the seed is passed. The files are in git, which is what makes that recoverable
rather than alarming.

### A meter is not a parameter, and its ballistics belong to the audio thread

Meters are a separate `Arc<Meters>` held beside the parameters, carrying atomics the audio
thread writes and the editor reads. The ballistics — instant rise, a stated fall in decibels a
second — run in `Meters::feed`, which the audio thread calls once a block with the block's peak,
the reduction in force and the frame count. `editor::meter` draws the number it is handed and
decides nothing.

Two questions came with the first bar, and both had an obvious answer that was wrong.

**Where the reading lives.** The obvious place is a parameter: the crate already carries values
from the audio thread to the editor that way, `tempo` on the Ring is exactly that, and a
parameter needs no new mechanism. But a parameter is a promise to the host as much as to the
panel: it appears in automation lanes, it is written into saved state, and
`the_host_sees_exactly_these_parameter_ids` pins it forever. **A level is none of those things.**
It is not set, not saved and not recalled, and a patch that restored a meter reading would be
restoring a measurement of audio that is not playing.

**Where the ballistics live.** The obvious place is the widget, which is where the drawing is and
where a fall rate looks like a drawing decision. It is not one. A panel repaints at whatever rate
the host and the display agree on, so a meter that fell by a fixed step per frame would empty
faster on a 144 Hz screen than on a 60 Hz one and **would be reporting the screen rather than the
signal**. The audio thread is the only place that knows how much time a block was.

Three alternatives were rejected. **A parameter per reading, hidden from the host** — the
machinery exists, since the Reverb already holds parameters the host cannot see, but held
parameters are still saved with the patch and still carry a default that means something; a meter
has no default worth storing, and the next person to read `param_map` would have to be told that
two of its entries are not settings. **Ballistics in the widget** — the fall rate would be a
function of the display, and it puts the only moving thing on the panel on the wrong side of the
audio/editor line, where no test can reach it without a window. **A ring buffer of samples, drawn
as a waveform** — a real option, and what a full metering section would want, but more mechanism
than two bars justify: a lock-free queue, a size that trades latency against memory, and a
drawing budget per frame, against two atomics that cost one store a block.

The reading is not automatable, not saved and not visible to the host, which is correct and is
also a thing someone will eventually ask for. A `Meters` is per plugin instance and per `Arc`,
so a second editor on the same instance sees the same bars, and a plugin that is never activated
reports its rest state rather than nothing. The widget's cell is a knob's cell exactly, so a
meter stands in a knob row without a layout of its own; a panel that gains a bar gains a knob's
width and no height. The fall rates are an invention — no measurement sets them — and they are
two named constants rather than numbers in a draw call, so the next person can argue with them
in one place.

## Retracted

### A polyline of identical points rasterises as a filled square

One bug came out of writing the knob, and it is worth recording because nothing in the project
could see it. `egui::Shape::line` takes a normal from each segment; a polyline whose points are
all identical has zero-length segments, the normals come out NaN, and the shape rasterises as a
filled square over the whole widget. **Every knob sitting at its minimum drew as a black box.**
The layout was right, the arithmetic was right, and the only symptom was in the pixels — which
the headless render is what made visible at all. `no_shape_tessellates_to_a_non_finite_vertex`
now walks every vertex in the frame, and it fails when the guard is removed.

### The height model fails permissively, which is worse than not failing

With the window following the layout, `the_layout_fits_the_artwork` is the only automated thing
between a layout change and a clipped panel — and it is optimistic. At 1672x1020 it passed while
the render still clipped a toggle row off the delay column, so it under-counts that column by
about a row. 1080 clears it, but **a guard that fails permissively is worse than none, because
it gets trusted.** Fixing the model matters more now than it did when the ceiling was fixed and
the slack was large.

### The spacebar fix that only ever worked on one platform

Reported from Reaper: the editor swallows the transport's spacebar, and every other plugin
passes it through. The diagnosis at the time was egui's — a clicked widget keeps focus,
`egui_wants_keyboard_input()` answers from whether *any* widget holds focus, so one click
anywhere took the key until the window closed. `release_the_keyboard` surrenders focus at the
end of every frame unless a value is being typed, three tests pin it, and the report was
treated as closed.

**It was not closed.** Dogfooding found the spacebar still gone, in *all* of the plugins, which
is the shape of a result that says the mechanism was never the one in play.

Reading down from the host: the VST3 `onKeyDown` path is not it — `on_virtual_key_from_host` in
`nice-plug-egui` returns `false` unconditionally with a `// TODO`, so the host keeps the key.
The key that reaches the editor arrives from the OS instead, through baseview's Windows message
hook. That hook grabs any keyboard message addressed to one of its windows, calls the window
procedure, **discards what it returns**, and blanks the message so nothing downstream sees it:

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

`egui-baseview` computes that status with care, consults `egui_wants_keyboard_input()` to build
it, and comments that this is what lets DAW shortcuts through. On Windows nobody reads it. The
macOS backend binds it (`let status = Self::trigger_event(...)`), so the fix works there and has
always been dead on Windows. `Frame::set_key_capture(KeyCapture::IgnoreAll)` is discarded by the
same line, so the knob the library offers for exactly this does not reach either.

Two things worth keeping. **A fix needs to be verified at the layer that was failing**, not at
the layer the explanation named: three tests passed, they were testing a return value that is
correct and unread, and no test of ours could have caught it because the discard is in a
dependency. And **a plausible mechanism that fits the symptom is not the mechanism** — egui
really does keep focus after a click, and that really would swallow the spacebar if anything
downstream were listening.

What remains is a choice rather than a fix, because the lever is in a dependency: honour the
status in a patched baseview, or stop the window taking Win32 focus so the message is never
addressed to it. Neither is a line of ours to change.

### The measurement that kept being wrong

Every layout change in one ticket broke `the_column_counts_match_the_layout`, and every time the
count the test derived from the source was right and the one written by hand was wrong. Six rows
in a column that had five. Five knob rows where four were modelled. **When a model and a count
disagree, the count is usually right, and a model that cannot be checked against one is a guess
with a number on it.**

The same thing happened a level up. Three band panels were given hand-computed widths — five
knobs, two gaps, a monitor label and two buttons — and the sum came out 92 points short of what
egui laid out. Rather than find the missing 92, those panels shrink-wrap and the width test skips
them: a sum maintained by hand against a layout is a sum that will be wrong again on the next
edit.
