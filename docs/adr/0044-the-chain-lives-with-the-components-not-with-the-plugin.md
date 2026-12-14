# ADR-0044: The chain lives with the components, not with the plugin

## Status

Accepted. Relaxes the rule in `reverb-core`'s header that nothing there knows the signal
chain, and does so for exactly one module.

## Context

`reverb-core` held components and no assembly; the plugin crate assembled them; and
`reverb-measure` depends on the core alone. The consequence was that nothing could measure
what the instrument does — only what its pieces do, one at a time. Every finding about the
whole was assembled by hand from measurements of parts, two preset notes once quoted mixing
times that reproduce under no method available (R52), and the test that guards preset notes
has to *forbid* measured figures rather than check them. That is R53.

The gap also has a shape worth naming: the claims most likely to be wrong are precisely the
ones about interaction. Series and parallel are positions on five controls rather than a
routing mode (ADR-0029, R21), which means the routing table in the plugin's header was a set
of assertions about the assembled chain that nothing could test.

## Decision

`reverb_core::engine` is the chain: the delay, the two pre-delay lines, the network, and the
shared output stage — micropitch, post filters, ducking, limiter — in that order, over plain
slices. It is the one module in the crate allowed to know the order of the stages, and the
crate header says so. The plugin keeps the parameters, the panel and the host contract, and
becomes the adapter it should have been.

Two details carry the design.

**Settings are made on the components, through accessors, not on a config struct.** A config
covering every parameter of every component would be a second copy of all of them, kept in
step by hand; `delay_mut` and `late_mut` hand out the pieces instead. What the engine owns is
the routing: the order, the feeds, the levels, the gate's position.

**Levels are ramps the caller renders.** A host smooths its parameters its own way, and a
block-linear approximation of that is audibly not the same thing on a moving fader, so the
caller writes one value per sample into `levels_mut` and the engine reads them.
`set_levels` fills them with a constant, which is what measurement wants.

## Alternatives

**A config struct over everything**, which is how R53 originally proposed it. Rejected for
now: the duplication is real and the engine does not need it to be measurable. A config
becomes necessary when presets must load into the measure crate, which is the rest of R53.

**Leaving the assembly in the plugin and giving `reverb-measure` a dependency on it.** That
makes the measure crate depend on `nice-plug`, a host framework, to measure DSP — and it
would still be measuring the plugin's parameter plumbing rather than the chain.

**A trait that both crates implement.** Nothing would be shared except the name.

## Consequences

The plugin's `process` is the adapter and nothing else: it resolves parameters onto the
components, fills the ramps, and hands over the block. The signal-flow diagram moved with
the chain, and the plugin header points at it, because one copy of each fact.

`reverb-measure --bin chain` now measures the instrument. Its first reading already says
something no component measurement could: the same network asked for a 2 s decay reads 1.72 s
behind the delay alone, 2.12 s in series and 2.52 s with the delay muted and the send up.
The routing changes the decay of the whole, which is exactly the class of claim the preset
notes were making blind.

Four of the engine's properties are now tests rather than prose: that the feeds place the
halves in series or parallel, that Late Level at zero is bit-comparable to a bare stereo
delay, that muting the delay does not stop it feeding the network, and that a 37-sample block
sounds like a 512-sample one. The last of those is what lets measurement capture at one block
size and a host run at another.

What this does **not** settle: a preset is still a pile of plugin parameters rather than a
config, so `no_preset_note_quotes_a_measurement` still forbids figures rather than checking
them. R53 stays open for that half.

## Evidence

`reverb-measure --bin chain`, and the tests in `engine.rs`.
