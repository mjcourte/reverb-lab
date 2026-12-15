# ADR-0054: The component crate is named for what it is, and its folders are a dependency order

**Status** Accepted · **Date** 2026-12-14 · **Amended** 2026-12-14 (the measure crate follows: `dsp-measure`, with `analysis` holding what any reverb could be measured by and `instrument` holding what only this one can, so the title's "component crate" is now both of them)

## Context

`reverb-core` was named when the crate was the reverb and the plugin was the product. Both
halves of that name stopped being true. ADR-0044 moved the chain into it, ADR-0045 moved the
presets in, and ADR-0053 turned one plugin into several front ends over one core, of which
Reverb is one and Delay is another. A crate named for one front end, holding the parts all of
them are built from, invites the next contributor to ask which of them it belongs to.

The flat `src/` compounded this. Twenty-five modules in one directory offer no reading order,
so a delay line and a table of named reverb landmarks sat side by side as if they were the
same kind of thing. They are not. `delay` would serve any instrument unchanged; `regions`
names nine landmarks in *this* instrument's space and is meaningless without it. Nothing in
the layout said so, and nothing stopped a primitive from reaching up into an instrument's
vocabulary. `fdn` already had: its test constructed a `DensitySpine`, reaching from a
component into a macro that exists to drive it.

## Decision

The crate is `dsp-core`, and `src/` is six folders naming the tiers, in dependency order:
`primitives` → `effects`, `dynamics`, `fdn` → `controls` → `instrument`. `denormal` and `util`
stay at the root because every tier reaches for them. `crates/dsp-core/README.md` is the map
and carries the table.

A `use` pointing down the list is expected and needs no comment. One pointing up is a design
question, and the answer is almost always that the thing being reached for belongs lower, or
that the reach belongs in a test helper. `instrument` is the only tier allowed to name a
particular instrument, which makes "could this serve a different one unchanged?" a question
with a location rather than a matter of taste.

`lib.rs` keeps re-exporting the public types flat. `dsp_core::Fdn` is the path call sites
use, so the tiers are a reading order for this crate and not a tax on the crates above it.

`dsp-measure` takes the same two decisions for the same two reasons. Its name said reverb
while it measures whatever the core assembles, and its lib put figures and the instrument
they are taken from in one flat directory: `analysis` now takes buffers and returns numbers
and knows nothing above that, `ir` drives a thing and records it, and `instrument` is the
part that names presets and builds the engine. The tool's own question — "would this serve a
different reverb unchanged?" — became a question about which module something is in. One
`SAMPLE_RATE` and one `engine_for` replace twenty and eight copies, so a figure's sample rate
and engine recipe are each a fact with one home rather than a convention held by repetition.

## Alternatives

**Keep the name and reorganise only.** Rejected: the name is what a reader meets first, and
the one thing the rename had to answer — which front end owns the core — is the thing a
reorganisation cannot say.

**Move `instrument/` out into a crate of its own.** This is the honest end state, and it is
not this record. The tier boundary has to be load-bearing before the crate boundary is worth
its cost, and a folder that can be lifted out whole is how that gets tested. Splitting first
would have fixed the boundary before anything proved where it goes.

**Path-based imports in the crates above.** Rejected. It would have made every tier visible
at every call site in `reverb-plugin` and `dsp-measure`, at the price of rewriting several
hundred imports to encode a layout this record expects to revise.

## Consequences

The three front ends and the measure crate changed only their imports. Nothing about the DSP
moved, so no measurement changes and none was re-run to justify this record.

The tier holding density, character and tone is `controls/` and not `macros/`, which the
project's own word for them would have given: a Rust module named `macros` means
`macro_rules!` definitions to everyone who has read any other crate, and a reader should not
have to be corrected by a module header. The prose keeps calling them macros.

The ADRs before this one name `reverb-core` and its flat module paths. They were rewritten to
the new names, because a decision record cites a crate so a reader can go and look at it, and
a record pointing at a path that does not exist has lost the only thing the citation was for.
The decisions themselves are untouched.
