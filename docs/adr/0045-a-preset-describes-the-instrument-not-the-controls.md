# ADR-0045: A preset describes the instrument, not the controls

## Status

Accepted. Follows ADR-0044, which put the chain in `reverb-core` and left the presets
behind.

## Context

A preset was a snapshot of the plugin's parameters: normalised times that mean nothing
without a range, tempo divisions that mean nothing without a host, link flags saying one
value is a copy of another, and eight enums that were `nice_plug` derives. `reverb-measure`
depends on `reverb-core` alone, so none of that was reachable from a measurement. The chain
moving into the core (ADR-0044) made the instrument measurable while its named starting
points stayed unmeasurable, which is the half of R53 that was left.

Two things could have closed the gap. The measure crate could have grown a dependency on
the plugin — but that inverts the dependency shape the project is built on and drags a
host contract and an editor into every measurement. Or a preset could stop being a
snapshot of controls.

The second is also the truer description. Two settings that resolve to the same figures are
the same sound however they were reached: whether a 320 ms time was typed into the Short
range or arrived as a dotted eighth at 112 BPM changes the control surface and nothing
else. What a preset is *about* is the instrument.

## Decision

A preset is `reverb_core::Settings`: one resolved description of the instrument, in the
units the engine works in — milliseconds, hertz, seconds, a count of lines, the core's own
enums. `Settings::apply_to` puts it on an [`Engine`](../../crates/reverb-core/src/engine.rs)
and returns the routing. The table of named presets lives in `reverb_core::presets`.

**The plugin resolves rather than applies.** `process` builds a `Settings` from its
parameters each block — ranges, divisions and links worked out there, where they belong —
and then calls the same `apply_to`. There is one implementation of "settings to
components", and the measured path and the played path are both that implementation. A
second one is how the drift R53 exists to remove gets back in.

What stays with the parameters is what only a control surface needs: which range a time was
typed into, whether a side was linked, which division a synced time came from. A resolved
preset cannot be inverted back into those — several ranges can express 320 ms, and nothing
in the figures says whether 250 ms was meant as a number or as a beat — so the plugin keeps
them alongside, as the annex that lets a preset write parameters back.

## Consequences

`cargo run --release -p reverb-measure --bin presets` plays every named preset and reports
its decay per band, its density and its mixing time. The first run of it found the decay
control to be honest in the 2 kHz band and long by a fifth to a quarter in the bass, which
is a property of the instrument that no measurement of a component could have shown.

A preset is complete rather than sparse, as it always was, and for the same reason: one
that set only some settings would leave the rest wherever the last preset put them. The
literals are written as `Settings::base()` plus overrides, which keeps the source short
while the result stays whole.

The test that forbids measured figures in a preset note (`no_preset_note_quotes_a
_measurement`) can now become a test that checks them, since the figures are reachable. It
has not been flipped yet: checking a note means parsing one, and a note is prose.
