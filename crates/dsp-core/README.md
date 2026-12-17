# dsp-core

Real-time audio components, and one instrument assembled from them. No dependencies, by
design: everything here is either arithmetic or a buffer, and anything that needs a host, a
window or a file belongs in a crate above this one.

The contract is in `src/lib.rs` and is short. No allocation, locking or panicking path
inside `process`; allocation happens in `prepare`, off the audio thread. Block APIs are the
fast path and the per-sample ones are reference implementations. Denormals are the caller's
responsibility at the boundary.

## The layout is a dependency order

`src/` is six folders and three files, and the order below is the direction a `use` is
allowed to point. Downwards is expected. Upwards is a design question, and ADR-0054 says
what to do with one. **Each folder carries its own `README.md`**, which is where the
decisions about it live; this page is the map and does not repeat them.

| Tier | Holds | Knows about |
| --- | --- | --- |
| `primitives/` | `delay`, `allpass` (`schroeder`, `lattice`), `filter`, `envelope`, `lfo`, `multitap` | nothing above it |
| `effects/` | `stereo_delay`, `tremolo`, `ringmod`, `micropitch`, `phaser` | primitives |
| `dynamics/` | `follower` (duck and swell), `gate`, `limiter` | primitives |
| `fdn/` | `network` (the feedback delay network), `mixer` (the matrix) | primitives |
| `controls/` | `density`, `character/` (one file per device), `tone` | the components each one drives |
| `instrument/` | `engine` (the chain), `settings`, `presets`, `regions`, `tank` | everything |

`denormal.rs` and `util.rs` sit at the root because every tier reaches for them, and
`lib.rs` re-exports the public types flat, so `dsp_core::Fdn` is the path call sites use.

Two of these need their reason stated rather than inferred.

**`controls/` holds the control macros**, not `macro_rules!` ones: one axis driving several
settings through staged knees, density walking the network from a delay to a wash, character
carrying a flavour and an amount, tone setting the decay's colour. They are the only tier
allowed to reach sideways into several components at once, which is the whole point of them.

**`instrument/` is the only tier that names a particular instrument.** Everything below it
would serve a different one unchanged. `engine` is the single module permitted to know the
order of the stages (`src/instrument/README.md`), and it is here rather than in the plugin so that what a
preset does can be measured through the path it describes instead of inferred from its parts.
`tank` is here for the same reason: a pair of amplifier stages arranged around the network is
an arrangement rather than a part, and it names a guitar amplifier.

## Tests

In the module they test, in a `#[cfg(test)] mod tests`, and there is no `tests/` directory.
A test name is a sentence and carries part of the documentation. Tests own the tables they
check (ADR-0018). Nothing here measures its own decay: every figure about the DSP comes from
`dsp-measure`, which drives this crate as a consumer.
