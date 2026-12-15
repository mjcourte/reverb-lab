# ADR-0055: The plugin crate is named for the collection it is, and the bundle for the product

**Status** Accepted · **Date** 2026-12-14

## Context

ADR-0053 turned one plugin into five, and the commit that renamed them to BitShop said what
it was leaving: *"The crates, the repository and the bundle keep their names."* This is that
deferral, taken up.

Three names disagreed with each other about one product. `cargo xtask bundle` wrote
`reverb-plugin.vst3`, because the bundler takes the bundle's name from the package when
nothing says otherwise. `cargo xtask bundle-variants` wrote `reverb-lab-avx2.vst3` and
`reverb-lab-avx512.vst3`, from a table of its own. Neither said BitShop, which is the name
on every panel, in `VENDOR_NAME`, in all five CLAP ids and in all five VST3 class ids. A
class id is sixteen bytes a host uses to find a plugin inside a saved project, so BitShop is
now the most permanent name the project has — more permanent than the repository's and more
permanent than any crate's.

The type names were half-migrated with it. `BitShopReverb` was the newest front end and
followed the new pattern; `ReverbLab`, `ReverbLabDelay`, `ReverbLabTremolo` and
`ReverbLabMicropitch` still named the old product, in the same export list, two lines apart.

`lib.rs` was the larger problem and was not a naming one. At 3470 lines it was three things:
the host-facing vocabulary, the shared parameter set, and the Lab front end with its host
contract and the export macros. The other four front ends were sibling files of 330 to 620
lines. So the directory read "a reverb plugin with four extras beside it", which is the
reading ADR-0053 had already made false. A crate exporting five plugins should say so in its
listing, and a reader meets the layout before the prose.

## Decision

**The package is `dsp-plugins`.** The workspace is then `dsp-core` → `dsp-measure` →
`dsp-plugins`, a dependency order whose names each say what the crate is, which is ADR-0054's
rule applied to the crate ADR-0054 left alone. The plural is the fact that needed saying.

**The bundle is `BitShop`, and `bundler.toml` at the workspace root is where that is said.**
The bundler reads it, so `cargo xtask bundle dsp-plugins --release` writes
`target/bundled/BitShop.vst3` and `BitShop.clap`, and the variants are `BitShop-avx2` and
`BitShop-avx512`. These are two facts and not one: what the code is, and what the product is
called. Keeping them apart is what lets either move without dragging the other, and the
product's name has somewhere to live that is not a package identifier.

`bundle-variants` no longer spells the bundle's name a second time to find the files it
renames. It reads them back — the one `.clap`, the one `.vst3`, the one architecture
directory, the one library inside it — which is the idiom that directory lookup already used
for the architecture, extended to the rest. The inner library's extension is the platform's
and not the bundle's, so it is carried over from the file found.

**The types are `BitShop<module>`,** matching the panel titles and the ids: `BitShopLab`,
`BitShopDelay`, `BitShopReverb`, `BitShopTremolo`, `BitShopMicropitch`. Parameter sets and
editor apps take no vendor prefix, since `DelayParams` and `DelayApp` were already the
pattern, so `ReverbLabParams` is `LabParams` and `ReverbLabApp` is `LabApp`.

**`src/` is four tiers and `front/`,** in the direction a `use` may point:

| Tier | Holds |
| --- | --- |
| `units.rs` | the host-facing choices, and how a typed value reads back |
| `params.rs` | the parameter groups a front end composes, and the Lab's whole set |
| `engine.rs` | the one resolve from parameters to `Settings`, and the render |
| `front/` | one module per exported plugin |

The Lab leaves `lib.rs` and becomes `front/lab.rs`, a sibling of the four it was the parent
of in the layout and never was in the design. `lib.rs` is 177 lines: the header, the module
list, the flat re-exports, `VENDOR_NAME`, the two allocation bounds, the export macros and
the test that holds the identities. The re-exports stay flat for ADR-0054's reason — the
tiers are a reading order for this crate, not a tax on `xtask` — which is also why no call
site in the other modules changed.

Three placements in that split are decisions rather than moves:

* **`MAX_DELAY_SECS` and `MAX_PREDELAY_MS` sit at the crate root.** All four tiers reach for
  them: a range promises them, the tempo clamp respects them, and `prepare` allocates against
  them. `dsp-core` puts `denormal` and `util` at its root for the same reason, so this is the
  project's existing answer to a fact every tier needs rather than a new one.
* **`engine_params` moved to the front end that composes it.** Delay and Reverb each built
  their own; the Lab's was the one left in the shared file, which made the shared file depend
  on a front end and made the pattern look like an exception.
* **The Lab's `state` field is crate-visible,** so `engine`'s tests drive the slew limiter
  and the block guard through an assembled plugin. The alternative was to build an
  `EngineState` by hand in those tests, and a limiter tested that way would pass with the
  front end never calling it.

## Alternatives

**Name the package `bitshop`.** The crate is the product, the product's name is frozen in the
class ids, and the bundle name would follow with no extra file: one fact instead of two. It
was the close second and is rejected on what a reader meets. `crates/bitshop` beside
`crates/dsp-core` teaches the brand where the other two teach the role, and the thing a
newcomer needs from a directory listing is which crate holds what.

**Keep `reverb-plugin` and rename only the types.** Rejected for the reason ADR-0054 rejected
the same offer: the name is what a reader meets first, and the one thing that needed saying —
that this crate is a collection — is the thing a rename of its contents cannot say. It also
leaves three bundle names for one product.

**Rename, and leave `lib.rs` whole.** Rejected. The rename alone changes the label on the
door, and the claim being made is about the shape of what is inside it. A 3470-line `lib.rs`
holding one of the five front ends is the old reading written in the layout, where it
outlasts any prose that contradicts it.

**Resolve `Application` against `FrontEnd` as well.** Not this record. `Application::Delay` is
a column view of the Lab and `headless::FrontEnd::Delay` is an exported plugin, which is two
words for things close enough to confuse, and ADR-0047 — where `Application` comes from — is
superseded. It is a real question, it touches the editor and `xtask`'s argument parsing, and
it is not a rename.

## Consequences

**No behaviour changed and no measurement was re-run.** 297 tests, the same 297, passing
before and after by name. Nothing about the DSP moved, which is the same reason ADR-0054 gave
for re-running nothing.

**The identities are untouched**, deliberately and by test. `every_exported_plugin_has_an_identity_of_its_own`
pins all five CLAP ids and all five class ids, and the point of renaming everything *except*
them is that a project saved against this suite still opens. The pinned parameter-id list is
untouched for the same reason.

**The ADRs and the engineering log were rewritten to the new names**, for ADR-0054's reason: a
record cites a crate so a reader can go and look at it, and a citation pointing at a path that
does not exist has lost the only thing it was for. Two things were deliberately **not**
rewritten, and the distinction is the rule: a citation is rewritten, quoted evidence is not.
ADR-0025 keeps `reverb_plugin+0xfaff2`, which is a symbol from a real minidump, and the log
keeps the class ids `ReverbLabFDN0001` and `RvbLabFdn4Delay1`, which are what a mutation check
was actually given.

**`homepage` was wrong and is fixed.** It read `github.com/mattjc/reverb-lab` against a remote
of `mjcourte/reverb-lab`, and it is `Plugin::URL` for all five front ends, which CLAP hands a
host as its manual link. Five plugins were advertising a dead link. Found while reading the
manifest for the rename, unrelated to it, and recorded here because the manifest now says in a
comment what that field reaches.

**One duplicated constant went.** `GAIN_SMOOTH_MS` was 20 ms in `lib.rs` and 20 ms again in
`micropitch.rs`; the Micropitch front end now reads the one in `params`. Tremolo's
`MIX_SMOOTH_MS` is the same figure under its own name and is left alone, because nothing says
yet whether a tremolo's mix ramp and a gain ramp are one fact or two.

**A stranded doc comment was reunited with its subject.** `GatePosition` had none: its prose —
"Where the gate sits in the chain", and the two positions being different devices — sat above
`Application`, fused to that item's own doc block, because `Application` had been inserted
between them. Splitting the file by subject is what surfaced it, which is an argument for the
split that was not anticipated.

**What the split did not find is dead code.** This was looked for, since a crate re-exporting
everything flat gets no help from `dead_code`: the probe was to narrow the public surface to
what `xtask` imports and let the compiler report what nothing reaches. It reported nothing, on
every target. The two `#[allow(dead_code)]` constants in `editor` are the layout model, read
only by the test that checks it fits the artwork, and documented as such.

**What it did find is a claim ahead of the code.** ADR-0053 says the feed matrix, the tremolo
feeds, `send` and the signal-path row are deleted — "Most of R90 is deleted" — and they are
not. `RoutingGroup` still carries the four feeds, `params.rs` still describes the group as
"the feed matrix, which ADR-0053 deletes", and the Lab's editor still draws a "Signal path"
section. Nothing here removes them: dropping registered parameters moves the pinned id list,
which is a host-contract change and owes a record of its own. The discrepancy is noted so the
next reader does not take the ADR's past tense for the state of the code.
