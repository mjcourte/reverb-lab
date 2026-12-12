# ADR-0021: Depend on published crates, not a git branch

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

The project had an unpinned git dependency on nih-plug, which has gone quiet. An unpinned
git dependency is whatever `main` was on the day it resolved.

## Decision

Move to nice-plug, the community fork that carried on and publishes to crates.io, so the
dependency is a version.

## Consequences

Five identifiers across six files, plus four breaking changes worth naming because they
are the shape of the framework now: `initialize()` became `activate()`; the editor became
an associated type instead of a boxed trait object; the egui adapter's two closures became
a `NiceEguiApp` trait whose `build` receives the `GuiContext` once rather than per frame;
and free repainting is gone in favour of a `RepaintNotifier`.

Two costs. `egui` is now a direct dependency pinned to the adapter's 0.37. And window size
is no longer persisted with preset state, which the framework dropped deliberately and
which fails to compile rather than silently doing nothing — the good failure mode.

All 140 tests passed through the move untouched, none of them knowing what a framework is.
That is the argument for testing the DSP core separately from the plugin shell.

## A feature-flag trap, recorded because it cost real time

After the move the editor rendered every glyph as a tofu box: layout correct, sliders and
toggles in place, no text anywhere. `default_fonts` is **not** a default feature — egui
0.37 has `default = []` and the font data is opt-in — and nice-plug-egui takes egui with
`default-features = false`. Adding a plain `egui = "0.37"` during the migration enabled
nothing, because enabling an empty default set enables nothing. The fix is to name the
feature.

Found by dogfooding, not by a test. No test in this project renders a glyph, which is a
known gap rather than an oversight.
