# editor

The panels, and the widgets they are drawn from. `lab.rs` is the Lab's layout, what the panels are and what goes in them; `metrics.rs` is every size the panels lay out against; `theme.rs` is every colour and the `Visuals` the panels read them through; `chrome.rs` is the window and the box a run of rows sits in; `widgets/` is the primitives each panel is built from. `meter`, `scope`, `sweep`, `diagram` and `userbank` are the widgets with geometry of their own and no stake in the layout.

Five primitives, and which one a parameter gets is a rule nothing enforces:

| Primitive | For |
| --- | --- |
| `knob` | every continuous parameter, without exception |
| `quad` | up to four dials in one knob cell: one control over voices that share a range |
| `toggle` | a switch, for bools: two states should not look like a range |
| `choice` | segmented buttons, for enums with exactly **two** options |
| `dropdown` | a combo box, for three or more: one row at any count, where segmented buttons wrap |

All of them make the host's begin/set/end gesture calls, so automation records every control, painted or not.

Closed ideas, and the measurements that closed them, are in `DEAD-ENDS.md`.

## The mathematics

### A knob is five times the area and a third of the width

A `ParamSlider` row is 378 points wide and 22 tall, 8316 square points; a knob cell is 78 by 108, 8424. Converting everything should therefore have made the editor far taller, and **it did not, because a row wastes its width**: three knobs fit across where one slider went, so four columns fit in a 1672-point window where three had been drawn with 450 points of it empty. Area per control is the wrong measure when the constraint is one dimension.

### Grain is clustering, and clustering is measurable

White noise cut into four levels looks like television static. Blurring the field first makes neighbouring pixels agree more often than chance, which is what reads as grain. At the shipped radius neighbouring pixels agree **0.581** of the time, where four levels drawn independently at the 1:2:3:4 weights would agree with probability

```text
    sum(w^2) = 0.300
```

The test's bar sits between the two and is mutation-checked at blur radius 0, where the blur is the identity and the figure falls to 0.300. That is the only thing standing between grain and static.

The cut points are **quantiles of the actual field**, not fixed thresholds, because blurring pulls a uniform field towards its mean: a fixed cut at 0.1 claims far fewer than a tenth of the pixels. Taking the cuts from a sorted copy makes the weighting exact at any radius.

### Why four grey levels cost as much on disk as a photograph

PNG's filters predict a pixel from its neighbours, and high-frequency noise is the case they cannot help with. Written as RGBA 8-bit, a four-level field spends 32 bits a pixel on two bits of information, so the two finishes come to 6,071,521 bytes as noise against 6,154,936 as photographs, 1.4 % less for 15 % more pixels. Both are within 400 bytes of each other, which is the giveaway: they are one field under two palettes, so the encoder is storing the noise and not the colours.

`png::BitDepth::Two` with a four-entry palette is the remedy and should take roughly an order of magnitude off, but `raster::encode_png` hardcodes RGBA 8-bit because that is what the editor render needs, so it wants a second encoder path rather than a flag. **Until that exists the bundle carries about 6 MB of baked noise.**

### A fall rate per frame reports the display, not the signal

A panel repaints at whatever rate the host and the display agree on, so a meter falling by a fixed step per frame empties faster on a 144 Hz screen than on a 60 Hz one. A fall quoted in decibels a second needs the block's duration, and the audio thread is the only place that knows it.

## Decisions

### The stylesheet is egui's own, and a tint names the voices it moves

The editor had no theme because nobody wrote one, not because it decided against one. egui already ships the stylesheet: `Style` and `Visuals`, which a knob track, a border and a label all read through `ui.visuals()` without naming a colour. So `theme.rs` populates one rather than inventing a second format beside it, which would be the `egui_flex` mistake `DEAD-ENDS.md` records in another dimension: a second sizing model beside the one that works.

The palette is **Okabe-Ito**, the colour-blind-safe qualitative set, because distinguishable is the entire requirement. A set of traces says which voice is which by colour alone, and a palette picked by eye says it only to an eye like the one that picked it. Two of the eight are unused: black, the ground being black already, and yellow, which at this stroke is brighter than the labels beside it. The accent is the palette's blue rather than its sky blue, because the accent sits behind white text in a chosen pill; sky blue is the first voice instead, where it is a line on a dark box and wants to be bright.

**A tint is an association and not decoration.** A trace drawn in one and a knob lit with it are the same voice, which is what lets a four-tap picture be read against the grid under it. A control that moves more than one voice carries one band per voice across its track, rather than a separate colour meaning "several": "this moves the left and the right" is a more useful sentence than "this moves everything", and it is the one the picture above is already saying. Four bands, because the widest grid here is four taps and a band thinner than a point stops being a band.

The tint is **ambient**. `tinted` sets it for a run of controls, so a knob, a pill and a switch all follow without taking a colour argument, where the alternative was a second knob for every combination of a tint and the three things a knob already varies by. It sets and restores rather than opening a child `Ui`, for the reason `widgets/knob.rs` gives about `add_enabled_ui`: a child cannot say how wide it is until its contents are in, so a run of knobs inside one stops wrapping.

What keeps the palette meaning anything is a test. egui's dark theme carries blues of its own that nobody here chose, in the hyperlink, the text cursor and the ring around a selection, and they are barely seen, which is the reason to deal with them rather than to leave them: a second blue beside the palette's would have been found by eye on the one day it mattered. `no_colour_in_the_visuals_is_one_the_palette_did_not_choose` walks every colour in the `Visuals` and asks that each is grey, which is the chrome, or one the palette chose.

### A panel owns its voices and its table, not a picture or a menu

Twelve panels each carried a hand-written preset menu, and three a hand-written sweep view. Both were the same code with the types changed, which is how the two of them came to disagree about things nobody chose: the menu was drawn at `PRESET_MENU_WIDTH` in four panels and at a bare `180.0` in eight, and the sweep's traces faded by 0.2 per voice in two panels and 0.35 in a third.

The line that settles what moves is **what a front end alone can know**. A table of presets is the front end's, and so is the rule for when a loaded name stops being true: the Reverb's presets resolve through the engine, so it watches its values settle where the others compare. A sweep's voices are the front end's too, a line, a tap and a read being different things. Everything after those is not, so `preset_menu` takes a table and hands back the index clicked, and `sweep_view` takes the voices and draws the box.

**A disagreement found this way is a question, not a bug to flatten.** Forcing one menu width on all twelve put the header wider than the sections under it on the three narrowest panels, which is the thing `PRESET_MENU_WIDTH` is named for preventing: the Spring grew 62 points of air beside its boxes. So the width stays the caller's with both values named, as `compact` is for a section. The trace fade is the other answer: one law, because a set of traces says which voice is which by how strongly each is drawn, and two panels answering that differently is two pictures that cannot be read against each other.

### The controls are a folder, the window is a file, and one routine paints a pill

`widgets.rs` said in its own header that it held "the controls a parameter gets, **and the frame they are drawn in**", which is two jobs. The frame is `chrome.rs`: the window, the ground, the section box, the column, and the measuring flag. The controls are `widgets/`, one file per kind: the dial, the switch, picking one of a set, and the text styles. A knob is a widget, so it is in there with the rest rather than beside the folder.

The router is unchanged, which is the point of having one. `mod.rs` re-exports the same flat list, so no front end's imports moved and no panel knows that any of this happened.

`select.rs` is where five spellings of "pick one of a set" became one. `choice`, `choice_row` and `steps` differed only in their container, and the Multitap's unit toggle was a sixth, hand-rolled over an atomic because it is not a parameter. So `pills` paints the run and reports the index clicked, the wrap stays the caller's because what a wrapped set means differs, and the gap between two pills is one named size rather than three copies of a literal. The unit toggle moved four points and is now spaced like every other set in the suite.

### A row of sections ends level by measurement, not by counting its rows

A panel's width here is set by the text inside it. A selector is a wrapped grid of `selectable_label` that breaks on the width of each variant's name, so thirteen note divisions come to five rows and six topologies to four, and no constant in this crate knows that; `headless::FrontEnd::measured_size` already gave up on the same arithmetic for the same reason. The Lab counted its rows for as long as every selector on it was a drop-down; its Medium became a row of pills like every other panel's, and it is measured like the rest.

So `layout::section_row` lays its sections out, takes the tallest, stores it and asks egui for another pass, which is how `Grid` resolves its column widths; `max_passes` is 2, so the one discard is honoured. The height it stores and feeds back is the **inner** height, inside the panel's frame. Feeding back the outer height instead grows the panel by its frame on every pass, which is a box that creeps rather than settles.

The stored height only ever grows. A row that discarded on a shrink too could sit between two heights asking for a pass forever, and in a live editor that is a panel that never stops laying itself out. The cost is that a section which genuinely gets shorter keeps the taller box until the editor is reopened, which is space in a box rather than a row that flickers.

**Level is not the same as balanced, and the Delay is what showed it.** Holding the LFO box to the Delay Lines beside it replaced a 120-point ragged step with a 120-point void. What closed the gap was stating the picture in knob cells and making it three cells tall rather than two, so the section's own contents come to what the row comes to. The row flushes the remainder; it cannot fill a section that is under-filled, and a large void in one is the panel telling you so.

**Where the void cannot be closed, the box should not stretch, which is `compact`.** Rolling the row across the other eleven found one case the Delay does not have: an Output box of one or two knobs standing beside a picture, on the Ring, the Phaser, the Micropitch and the Flutter. Stretched to a scope's height it is a tall empty frame, and framed emptiness reads as broken where the same gap outside the box reads as a small box meaning what it says. A compact section keeps its own height and still sets the row's, so its neighbours reach it when it is the tallest. Which one a section wants is a judgement a render settles, not a rule: seven panels wanted none of them.

**A row levels what it draws itself.** The Multitap's top row keeps `horizontal_top`, because `engine_medium` draws the box between its two sections and the Mega draws that same helper in a column; a helper that takes a row cannot serve both, and a row that levelled two boxes of three would be worse than one that levels none.

### The knob is written here, and the wheel turns it without a click

A knob as a sixth primitive was asked for, pointing at `egui_knob` rather than writing one. What settles it is what a crate could have supplied: the bar is `ParamSlider`'s gestures, begin and set and end around every change, reset, fine adjustment, and typing a value. **None of that is drawing.** A generic knob widget hands back an `f32`; the gesture plumbing, the `ParamSetter` calls and the entry buffer would have been written here anyway, and the arc is about twenty lines.

The wheel turns the knob under the pointer without clicking it first, and the drag is vertical. Both go through one `knob_step`, so the two gestures cannot drift apart, and the clamp lives there rather than in each caller. A wheel notch is wrapped in its own begin/end pair rather than being treated as the middle of a drag: a host records a parameter change between a begin and an end, and a stream of sets with no end is a gesture that never finishes, which automation reads as one long drag or as nothing. The wheel delta is zeroed once consumed, because without that the `ScrollArea` around the columns takes it as well and the panel slides while the knob turns.

**A turn adds up between frames.** Each frame used to start from the parameter's own value, and a stepped parameter reads back as its step, so any frame's movement short of half a step was thrown away. Half a step is 20 points of drag on six choices and 8 on the thirteen note divisions, so a slow drag across six choices never left the first, divisions passed only at an ordinary speed, and a fine drag stuck on both. `Turn` keeps where the turn has got to in egui memory, with the step the parameter snapped to from there; the next frame goes on from it so long as the parameter is still on that step, and starts again from the parameter when an automation lane, a preset or a reset has moved it. The dial is drawn at the parameter's step and not at the turn, so it points at what is set.

**A stepped knob marks its steps.** A short tick sits just outside the track at the centre of every step, so the stops can be seen before the knob is turned. The steps are read off the parameter's own snapping, probed across the travel once per knob, so an enum, an integer and a float with a step size are all found and a skewed range puts its marks where its values fall. More than 64 stops is a continuous control in all but name, a threshold in tenths of a decibel, and gets none; and marks closer than 4 points along the track are left off, because they read as a ring, which is why Voicing's forty-nine semitones on a quad are unmarked.

The editor owns a widget, which is more to maintain than a dependency would have been. In exchange it owns the gestures, which are the part that matters and the part no dependency was going to provide.

### Every continuous control is a knob, and the panel shows only what is live

Using the knob for five controls and leaving everything else a slider would have meant two visual languages for the same kind of thing, with nothing but history to say which control got which. The measurement that made it free is above. The `row` primitive was deleted rather than left unused, and with it the last use of `nice_plug_egui::widgets`.

Three things follow from the knob being small, and each is a rule rather than a one-off.

**A knob states its own ends.** They are formatted by calling the parameter's own `normalized_value_to_string` at 0 and 1, never read off a `FloatRange`. That is what makes a dynamic end work: the delay times are a plain 0..1 parameter whose formatter runs the value through `DelayRange`, so the ends follow the Range drop-down from `0.1–20` to `100–2000` without the editor knowing that `DelayRange` exists.

**A cell shows whichever parameter is live.** `process` picks the delay time from either the Time parameters or the Div ones, and the other pair contributes nothing at all. A panel showing both shows two controls that do not reach the audio, which is worse than not showing them: turning one does nothing and says nothing about why. This is not the kind of mode ADR-0029 refuses, that rule being about the signal path. Here there is one structure, one live parameter, and a cell that shows which; the obstruction is already in the code and the editor was simply not reflecting it.

**A target is named once.** Six knobs reading Delay Depth, Delay Rate, Reverb Depth, Reverb Rate, Matrix Depth and Matrix Rate repeat the target three times and the quantity twice, and at 78 points it is the repeated half that survives truncation. Captioned, they read Depth and Rate under a heading that says what they modulate. A caption costs a line and saves more, because a group wraps as a unit: three pairs fit two per row where six loose knobs wrapped four-and-two.

**A set of choices is a knob only if it is ordered.** A knob spreads its values over the whole travel, so six choices sit a fifth of a turn apart. Since a turn adds up between frames (#167) a stepped knob walks them without sticking, so where the choices run from one end to the other, as the Cascade's intervals run from an octave up to an octave down, a knob reads as a range does. A set with no order, such as a medium or a topology, is pills or a menu, because a turn past its neighbours says nothing. `DialParam` has no blanket impl for `EnumParam`, so each enum a knob turns is named beside the impl, and a knob on any other does not compile. `TempoDivision` is one, as the synced half of `knob_switched`: there the dial reads milliseconds or a division as Sync says, as a delay's time knob does on hardware, and a cell that changed widget with Sync would move under the pointer.

### A tab that is shut is still laid out, so it has to be kept quiet by hand

The Lab lays every tab out each frame and hides the closed ones with `UiBuilder::invisible`, which is what keeps the window from resizing when a tab is chosen. egui's `invisible` hides the paint and disables the widgets, and a disabled widget takes no click and reports no hover, so a shut tab cannot be operated. **Its rects stay in the hit test**, though, and the disabled hover text asks only whether the pointer is inside one: before `explain` gated that on `Response::visible`, resting the pointer in Late where an Early knob sits explained the Early knob, the shut tab winning because a layer shows one tooltip and the tabs are drawn in order. Anything else keyed on the pointer rather than on a gesture has the same hole in it.

### A control is one cell, and each dial in it is a voice

A tap grid is a cell per control, each holding a dial per tap. The four dials are one range, so the cell names the control once, the tint says which tap each arc belongs to, the scale is drawn once because the four agree on their ends, and the readout names the dial it is reporting. A knob each costs a row each, and a cell each costs one row: the Multitap opens at 982 by 651 where it stood at 932 by 1079, and the Mega at 1032 by 879 where it stood at 1428 by 1181, two engines being two of everything saved.

**A dial that cannot be reached is worse than a dial that is small.** Every Level dial turns whatever the engine is reading, because Level is how a tap is brought in and gating it on the count it decides leaves a pattern of one tap with no reachable second. Every other cell fades the dials past that count, as `knob_enabled` fades a whole cell, and a faded dial will not move.

A dead dial is drawn through a child `Ui` rather than `ui.disable()`, which would take the three dials after it as well, and rather than `ui.scope`, which allocates what the child used and would stand the cell off the height model by an item spacing a dial.

Hiding an inert control is one answer and does not generalise. It works here because there is another control to show in the same place. Where a control is inert with nothing to replace it, the right-hand side in mono or Ring Separation at one ring, the choice is still disable or hide, and that is still open.

### Every oscillator is drawn in one box, called LFO

The panels had grown their oscillators separately, so the same thing was called Modulation, Sweep Shape, Shape, Flutter and Detune Drift. Depth sat beside the picture on the delays and two boxes away from it on the Tremolo and the Ring. `lfo_body` is the box, and a panel draws it under `LFO`, qualified by stage only where a panel holds several, as the Lab's Early LFO is.

**Depth is the relationship between an oscillator and its target, and everything else is the oscillator's.** So a box is its targets' Depth, then Rate, then anything that moves the oscillator rather than a target, such as Stereo, in a column beside the picture, with Shape, Skew, Bias and Jitter always under it. An oscillator with two targets gets two depths, which is the Flutter's Sweep and Release. A depth that belongs to one voice of several stays in that voice's column of a grid, as a tap's and a Modulation voice's do, because the grid is where a voice's own controls are read across.

**The picture is the caller's**, because every panel draws its oscillator in its target's units: the sweep in milliseconds, the phaser's notch in hertz, the tremolo's gain. Only the arrangement around the picture is shared, which is the line drawn above for presets and sweeps: what only a front end can know stays in the front end.

**Several oscillators share one box, and each cell becomes a quad.** Oscillator *i* is `Tint::voice(i)` in its trace, in every dial and in a legend naming its target under the picture, so the tint carries the routing and the box costs the same cells at three oscillators as at one. The binding is fixed, one oscillator per target. A send panel with a Depth per target lit by its source was considered and is not built: it earns its place only when one oscillator feeds several targets that live in different places, and until then it splits one oscillator across two boxes. Four is the limit, because a quad and the palette both stop there.

**In a column a panel wide the wave goes under the whole box.** The side column and four shape cells are five cells across, and the Lab's columns are four. So when the picture is narrower than the wave row, which the early, pitch and tremolo pictures on the Lab are when they take the room left beside their side columns, `lfo_body` centres the row under the box rather than under the picture: still under the trace, at the cost of the height the side column already had. Every other box has a picture at least as wide as the row and is unchanged.

### The background is generated, so the layout decides the window's size

`cargo xtask background [WIDTHxHEIGHT] [seed]` writes both finishes into `crates/dsp-plugins/res/`, and `assets::SIZE` is edited to match. The generator lives in the `background` module, beside the encoder it uses; xtask only writes files.

The earlier decision inverted the relationship, making the artwork the window and the computed figure an assertion that the layout fitted inside it. **That was right for the reason it gave**, a photograph in a window of some other size being either scaled, which softens every detail it was drawn sharp for and softens it differently at every size, or leaving part of the window uncovered.

**The premise changed, and the decision follows the premise.** What exists is two files of dark noise, not photographs. Meanwhile the layout moves every few days, and with the artwork authoritative every move is pressed against a fixed ceiling: grouping the modules into their parent panels put the tallest column at 774 points against 703 available, with **nothing wrong with the layout**, and the only remedy left was to redraw a picture. A background that is computed has no such ceiling, because its size is an argument.

The picture is **two bits, four grey levels and no more**, weighted **1:2:3:4 from lightest to darkest**, so four tenths of the pixels carry the darkest level and one tenth the lightest. That weighting is what makes it read as a dark panel rather than as neutral grain, and it is the whole of the art direction. What makes it grain rather than static, and what the levels cost on disk, are in the mathematics above.

Three things the earlier decision settled still hold: `assets::SIZE` is a claim written down and checked against the files rather than measured from them, both files are baked in with `include_bytes!` because a plugin has no reliable working directory, and `every_computed_window_is_a_fixed_point` still fails the suite when a layout and its window disagree. Only the direction of the constraint is reversed.

**The photographic reasoning returns intact if a photographic ground does.** Nothing here shows it was wrong; it was right about photographs, and this is about not having any. Should the finishes arrive as compositions with light in particular places, they cannot be generated by this scheme and the constraint goes back the way it was. That is a premise to re-examine, not a decision to re-argue.

**Regenerating changes every pixel.** The seed is an argument and defaults to 7, so a regeneration meant to change only the size will change the grain too unless the seed is passed. The files are in git, which is what makes that recoverable rather than alarming.

### A panel opens no taller than 1080 points, and past 720 it is worth a look

The window follows the layout, so nothing stopped a panel from growing past the bottom of a screen, and the Lab did. A screen is wider than it is tall, so width is the cheaper direction. `no_front_end_opens_taller_than_a_screen` holds every front end to `headless::MAX_HEIGHT`. Over `headless::TALL`, `cargo xtask render` and `cargo xtask check` print a warning and pass: a tall panel with a reason is fine, and one that grew a row at a time should be noticed.

The height is the panel's and not the window's: a host's own frame comes on top of it.

### A bar that reports a box's knobs stays in their row

An Output box is the wet filters, the blend, the level and the bar that says what the three of them did to it. The two filters are one `group` captioned Wet Filters, the target named once, as the Lab's pairs are. `knobs` wraps at `KNOBS_PER_ROW`, so the bar went to a row of its own, where it read as a second subject rather than as the row's own reading.

`knob_row` is that run on one line, however many cells it is handed, **spaced as `knobs` is**. The flush `grid_row` would have done the job and taken twelve points out of a three-cell row with it, and the Tremolo pins the width of its picture to the row of sections above it: a row that stops wrapping should not also change width.

### A delay line is a picture drawn from marks, and the line is told apart by register

The panels put their visual weight on the modulation picture and none on what these plugins are: a line read from several places. `diagram.rs` draws that, and it is handed its marks for the reason `scope.rs` is handed its curve. A widget that read the parameters would be a second resolve beside `engine_time` and `live_taps`, and the first time the two disagreed the picture would be the convincing one.

**A mark's colour is the tap's, so it cannot also be the line's.** A mark and the column of knobs that moves it have to be one voice, and the Mega hands both of its grids the same four. A line past the first is therefore drawn as rings rather than discs, with a legend naming which is which, and that is the only thing in the picture that says which grid a mark came off.

**Feedback is a ghost of the whole pattern a lap later**, not a number in a corner: the loop writes back at the line's own time, so the cluster arrives again shifted by it and quieter by the gain. A lap the loop has silenced is dropped rather than drawn at the radius floor, or a delay at no feedback would show a train. A gain past unity is not held down, because that is reached only with a device in the loop that bounds it, so the train sits at the top rather than growing.

**Which of a tap's two quantities gets the vertical axis is open**, and `Axis` is the question rather than a setting a panel should keep: the image can have it, with the level as the mark's size and weight, or the level can, with the image as a lean off each mark. `cargo xtask render swatch:diagram` draws the worst case the suite holds, two lines of four taps with their repeats, at a panel's width and at twice it. The answer belongs here once a render has settled it, and the loser goes.

### A meter is not a parameter, and its ballistics belong to the audio thread

Meters are a separate `Arc<Meters>` held beside the parameters, carrying atomics the audio thread writes and the editor reads. The ballistics, instant rise and a stated fall in decibels a second, run in `Pair::feed`, which the audio thread calls once a block with an amplitude, the reduction in force and the frame count. `editor::meter` draws the number it is handed and decides nothing.

**A parameter is a promise to the host as much as to the panel**: it appears in automation lanes, it is written into saved state, and `the_host_sees_exactly_these_parameter_ids` pins it forever. A level is none of those things. It is not set, not saved and not recalled, and a patch that restored a meter reading would be restoring a measurement of audio that is not playing.

**The ballistics are not a drawing decision**, for the reason in the mathematics above.

A `Meters` is per plugin instance and per `Arc`, so a second editor on the same instance sees the same bars, and a plugin that is never activated reports its rest state rather than nothing. The widget's cell is a knob's cell exactly, so a meter stands in a knob row without a layout of its own and a panel that gains a bar gains a knob's width and no height. The fall rates are an invention, no measurement setting them, and they are two named constants rather than numbers in a draw call so the next person can argue with them in one place.

### A difference grows from the middle, and has a state that is not a number

The balance bar reads how far the level leaving sits from the level arriving, so it has two signs and a player wants the sign before the figure. `MeterOrigin::Centre` fills from the middle of the track outward, up for over and down for under: the bar's length is how much correction is wanted and its side is which way, both readable without reading. The scale signs both of its ends for the same reason, since an unsigned `12` at the top of a bar is a level everywhere else in this editor.

**The reading at rest is NaN, not zero.** Zero is a finding: it says the plugin is passing the level through. A bar that opened there would be claiming a measurement of audio that has not played, which is the same fault as a saved meter reading. The widget draws the absence as an empty track and `--`, and returns before any geometry is computed from the value, which is also what keeps a non-finite vertex out of the frame.

**It is measured only while the editor is open.** Two A-weighted passes over every block cost more than the whole of some front ends do (`dsp-bench/README.md`), for a bar nobody can see. Closed, the reading returns to NaN rather than holding a figure the patch may have moved away from, and opening starts both windows empty together, which is how they start when playback does. The gate and ducker bars are not gated: what they publish is the detector's own state, which the sound needs anyway.

The window is the caller's, as every other bar's is. Twelve decibels either way comes from `meters.rs` with the rest of the policy: what counts as a reading, how long it is measured over and when it is held are all decisions about the measurement, and the widget's job is to draw the number it is handed.

**A knob over a signed range does the same.** Its arc grows from zero and a tick marks where zero is, because an arc from the low end draws a centred pan as half of something. The origin is the parameter's own zero rather than the middle of the travel: Makeup runs further up than down, and an arc from its midpoint would light a dial that is doing nothing. `DialParam::zero` reads it off the range, so a signed parameter needs nothing said at the call site. Out Gain is stored as a gain and never goes negative, so for a dial that reads in decibels the readout decides instead, and it lights from 0 dB. A range that only touches zero, such as a threshold, still fills from its low end. **A reset returns a marked dial to its mark**, not its default: the micro-pitch voices and the taps default their pans to the sides, so a reset to the default put a pan back hard over when the gesture was reached for to centre it.

### A detector gets one cell with two bars, and the threshold is drawn on it

A gate, a ducker and the Flutter's compressor each report two numbers, the key their detector heard and the reduction they decided on, and `meter_pair` draws both in one knob cell rather than taking two. They are one picture: a key crossing a threshold, and what follows from it. The detectors are linked anyway, one envelope over the key pair's peak and one gain applied to both channels, so there is exactly one of each to show and no per-channel bar to leave out. Two cells would also cost every dynamics box a knob of width, and the Lab's columns are a panel wide, which is four cells and no more.

**The threshold is a hairline across the key track**, which is the whole reason the pair is worth drawing: setting a gate is reading a key against a threshold, and a bar without the line is a number the player still has to compare by eye against a knob two cells away. It is drawn last, over the fill, because a key sitting over its threshold is the state the tick exists for and a fill painted on top would hide the line in exactly that state. It is drawn only when the window holds it, the rule the zero line already followed, so a gate threshold below the floor shows no tick rather than one pinned to the bottom pretending to be a reading.

`paint_bar` therefore takes the one level on its scale worth marking rather than assuming zero: zero on a level or a difference, the threshold on a key. One routine still draws every bar in the editor.

**The two windows differ and both are the caller's.** A ducker's Amount stops at 24 dB and a gate's Range reaches 80, so a gate reads its reduction against the meter floor and everything else against `GR_FLOOR_DB`. That constant moved from the Flutter's panel into `meters.rs` when the gate and the ducker started wanting it, because the rest of the window policy was already there.

### A bypassed detector still hears

`Gate` and `Dynamics` follow their key whether or not they are in circuit, and the bypass stops at applying the gain; `Compressor` never had a bypass to stop at, its curve simply going flat at 1:1. A player finds a threshold by watching the key against it, and at Ratio 1:1 or Duck 0 dB, which are the defaults, a detector that returned early would leave both bars dead until the device was already engaged. The signal is untouched either way and `--bin gate` prints the same figures to the digit, which is what says the change was to the gain path and not to the detector. `dsp-core/src/dynamics/README.md` carries the cost.

### The copyright mark is painted, not laid out

The plugins are GPL-3.0, so whoever has a binary is entitled to its source, and nothing a player could see said where that source is. `chrome` is the one window all thirteen panels open through, so the mark is written once there and cannot be on twelve of them and missing from the thirteenth.

Painted straight to the painter rather than added as a widget. What `chrome` returns is what sizes every window, and a widget inside the measured frame would grow all thirteen by a line: `every_front_end_opens_at_the_size_its_layout_asks_for` is what would have caught that, and painting means there is nothing to catch.

It sits in the **left** of the two bottom corners. The right one is where `ResizableWindow` paints its drag grip, after the contents close, so a mark there is hatched over at its last few characters. The left corner is clear: the inset is under `WINDOW_MARGIN`, which every panel already leaves.
