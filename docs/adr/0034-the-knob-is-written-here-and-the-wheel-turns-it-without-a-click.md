# 34. The knob is written here, and the wheel turns it without a click

Accepted.

## Context

R39 asked for a knob as a sixth primitive, and pointed at `egui_knob` rather than writing
one. Two facts decided it, both checked rather than assumed:

* `egui_knob` 0.6.5 declares `rust-version` 1.95; this workspace declares 1.80, so cargo
  will not take it.
* The version that does resolve, 0.4.0, depends on `egui ^0.35`. The editor is on 0.37.
  A crate named for a widget is a different crate at a different egui version, which is
  the trap the `egui` dependency comment in `Cargo.toml` already records for
  `default_fonts`.

Neither is fatal on its own — a `rust-version` bump is a decision available to us. What
settles it is what a crate could have supplied. R39's own bar is `ParamSlider`'s
gestures: begin, set and end around every change, reset, fine adjustment, and typing a
value. None of that is drawing. A generic knob widget hands back an `f32`; the gesture
plumbing, the `ParamSetter` calls and the entry buffer would have been written here
anyway. The arc is about twenty lines.

## Decision

Write the knob here, in `editor.rs`, beside the five primitives it joins.

The wheel turns the knob under the pointer without clicking it first, and the drag is
vertical. Both go through one `knob_step`, so the two gestures cannot drift apart, and
the clamp lives there rather than in each caller.

A wheel notch is wrapped in its own begin/end pair rather than being treated as the
middle of a drag. A host records a parameter change between a begin and an end; a stream
of sets with no end is a gesture that never finishes, and automation reads it as one
long drag or as nothing.

The wheel delta is zeroed once consumed. Without that the `ScrollArea` around the columns
takes it as well, and the panel slides while the knob turns.

## Consequences

The editor owns a widget, which is more to maintain than a dependency would have been. In
exchange it owns the gestures, which are the part that matters and the part no dependency
was going to provide.

One bug came out of writing it, and it is worth recording because nothing in the project
could see it. `egui::Shape::line` takes a normal from each segment; a polyline whose
points are all identical has zero-length segments, the normals come out NaN, and the
shape rasterises as a filled square over the whole widget. Every knob sitting at its
minimum drew as a black box. The layout was right, the arithmetic was right, and the only
symptom was in the pixels — which R48's headless render is what made visible at all.
`no_shape_tessellates_to_a_non_finite_vertex` now walks every vertex in the frame, and it
fails when the guard is removed.
