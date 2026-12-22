# Contributing

This page is the contract for anyone working in this repository, human or agent. [`CLAUDE.md`](CLAUDE.md) and [`AGENTS.md`](AGENTS.md) add only what is specific to an agent and repeat nothing from here.

The conventions below are unusual and strongly held. Violating them is the main source of rework, which is why this page exists before the code does.

## Orientation

Four crates plus an xtask, with a deliberate dependency shape:

| Crate | What it is |
| --- | --- |
| [`crates/dsp-core`](crates/dsp-core/README.md) | Every DSP component, and **no dependencies at all**. Six folders that are tiers: `primitives` → `effects`/`dynamics`/`fdn` → `controls` → `instrument`. A `use` pointing down that list is expected; one pointing up wants an ADR ([ADR-0054](docs/adr/0054-the-component-crate-is-named-for-what-it-is-and-its-folders-are-a-dependency-order.md)). |
| [`crates/dsp-plugins`](crates/dsp-plugins/README.md) | The BitShop front ends, from one build and one bundle ([ADR-0053](docs/adr/0053-the-plugin-becomes-a-suite-of-front-ends.md)). Four tiers in dependency order: `units` → `params` → `engine` → `front/`. Owns the parameters, the panels and the host contract, and decides neither the order of the stages nor what a setting means to a component. |
| [`crates/dsp-measure`](crates/dsp-measure/README.md) | IR capture and analysis, depending on `dsp-core` only. A tool, not a library consumer: every claim about what the DSP does is expected to come from it. |
| [`crates/dsp-bench`](crates/dsp-bench/README.md) | What things cost, as Criterion benchmarks at two levels: the components and `Engine`, and every front end through its own `process`. The one tool that sees the plugin side. |
| `xtask` | Bundler, and the editor render that needs no host. |

Every component in the core knows nothing about the signal chain, with **one deliberate exception**: `instrument/engine.rs` *is* the chain, and lives there so that what a preset does can be measured. It is one assembly that two front ends view, not the suite's instrument, and a stage no panel draws does not belong in it. The crate root re-exports the public types flat, so `dsp_core::Fdn` and `dsp_core::fdn::network::Fdn` both reach, and call sites use the short form.

**The central design claim.** Delay and reverb are one structure, not two effects: an FDN whose mixing matrix is the identity is a bank of independent delay lines, and the same FDN with the matrix opened up is a reverb. So delay, multi-tap and reverb are positions on one axis, and `Density` is the control that walks it. Read [ADR-0028](docs/adr/0028-the-continuum-is-one-matrix-parameter.md) and [ADR-0029](docs/adr/0029-what-is-allowed-to-be-a-mode.md) before proposing anything that adds a second signal path or a mode switch.

Worth knowing before changing anything in the core: `fdn/network/` is the network itself; `fdn/mixer.rs` is the feedback matrix, generated from scatter and rings and never exposed element-wise, because element-wise control costs the losslessness guarantee; `effects/stereo_delay/` is a complete stereo delay in front of the FDN, so turning the late level to zero leaves a usable delay; `controls/` holds the three macros, each one axis driving several settings with **staged** rather than parallel knees; `instrument/regions.rs` holds named landmarks as *volumes* in a continuous space rather than presets.

## The loop

```sh
cargo test -p dsp-core            # the cheap loop
cargo t                           # the whole suite: every lib but dsp-bench, which holds no tests
cargo test -p dsp-core mixer      # one module, filtered by name substring
cargo fmt --all                   # rustfmt.toml sets max_width = 100
cargo clippy --workspace --all-targets
cargo doc --workspace --no-deps   # intra-doc links are part of the bar
```

Scope by package while iterating. `dsp-core` has no dependencies and the plugin's GUI brings in about three hundred, so the first line is seconds and a full run is not. Every test lives in a lib, so `--lib` is the whole suite rather than a subset, and `cargo t` leaves out `dsp-bench`, which holds no tests and would compile the plugin crate a second time; plain `cargo test --workspace` differs only by building a libtest harness for each of the measure crate's bins, none of which holds a test. Tests build at `opt-level = 2` with the checks still on, and `[profile.test]` says why.

Bundling and rendering:

```sh
cargo xtask bundle dsp-plugins --release             # target/bundled/BitShop.{vst3,clap}
cargo xtask bundle-universal dsp-plugins --release   # one macOS bundle, both architectures
cargo xtask render reverb                            # any panel to a PNG, without a host
```

[`scripts/`](scripts/) wraps these `xtask` commands and runs them from any directory, as `.sh` for Unix and `.cmd` for Windows. Arguments pass through, as in `scripts/render.sh reverb 900x600`.

`cargo xtask fingerprint` prints a hash of every front end's output on one fixed signal, so a change that should alter no sound can be shown to alter none: run it before and after and compare. A panel name and `id=value` pairs narrow it, as in `cargo xtask fingerprint cascade cslen=4`.

Putting out a version is [`docs/RELEASING.md`](docs/RELEASING.md).

Measuring. `dsp-measure` has a default run plus single-purpose bins (`throb`, `chorus`, `taps`, `topology`, `presets` and the rest, listed in its README):

```sh
cargo run --release -p dsp-measure -- --t60 2.0 --damping 6000
cargo run --release -p dsp-measure -- --density-sweep
cargo run --release -p dsp-measure -- --regions
cargo run --release -p dsp-measure --bin topology
```

Benchmarking. Save a baseline before a change and compare after it, and read [`dsp-bench`](crates/dsp-bench/README.md) on how far two runs differ with no change at all:

```sh
cargo bench -p dsp-bench --bench plugin -- --save-baseline before
cargo bench -p dsp-bench --bench plugin -- --baseline before
cargo bench -p dsp-bench --no-default-features --bench core   # without building the GUI
cargo xtask bench plugin -- meters                           # run, then record in dsp-bench/results/<machine>.csv
```

**Always run a measurement bin `--release`.** Debug-build DSP measurement is unusably slow. Output goes to `out/`, which is gitignored.

**There is no CI.** The bar is yours to meet before you open a pull request, and "clean" means all five of: tests pass, zero warnings, `cargo doc` clean, `fmt` clean, and whichever measurement bins your change touches re-run and the figures reported. `cargo xtask check` runs the first four, plus a build on the `rust-version` toolchain, and stops at the first failure. The bins stay yours, because only you know which ones a change touches. To run the check before every push:

```sh
git config core.hooksPath .githooks
```

Always format before committing, and just run the command rather than first checking whether it would do anything.

## The real-time contract

`dsp-core`'s crate header is the contract and is short. No allocation, locking or panicking path inside `process`; allocation happens in `prepare`, off the audio thread. `no_front_end_allocates_inside_process` in `dsp-plugins` drives every front end through a stub host and fails on the first allocator call. Clippy refuses a lock or a channel (`clippy.toml`) and a call that panics outside a test (the two crate roots), and the tests beside that one play every front end at extreme parameters, tempi, rates and samples. Slice indexing is still yours to check, because no lint here covers it. A panic that does happen is caught by `containment.rs`, which silences that plugin until the host activates it again, because one that reached the host would abort the DAW. Block-oriented APIs are the fast path and per-sample ones are reference implementations for clarity. Denormals are the caller's responsibility at the boundary, which is what `DenormalGuard` is for. `panic = "unwind"` in the release profile is deliberate, because it is what lets that catch work.

Two build targets and no others, each given its level by its own `[target.'cfg(target_arch = ...)']` block rather than by `[build]`, which would apply one architecture's level to both. x86 is `x86-64-v3` and **never** `target-cpu=native`: a native build on an AVX-512 host crashed a Comet Lake machine on `vcvtusi2ss` ([ADR-0025](docs/adr/0025-name-the-instruction-set-in-the-artifact.md)). arm64 names no level, because the AArch64 baseline already has NEON and FMA.

## How to decide things

General, and in rough order of how often they settle an argument here:

* **Extend what exists before adding something new.** A new component beside an old one that nearly does the job is two things to keep true.
* **No bandaid while the root cause is unknown.** Find the mechanism first; a fix that works for a reason nobody can name is a fix that will come back.
* **Prefer the most common, most battle-tested pattern** over a clever one, and cross-check a proposed pattern against the idiom of the language before adopting it.
* **Balance a dependency against the code it saves.** A large dependency chain for a job a small amount of code does safely and completely is a bad trade, and so is re-inventing a wheel that rolls. The knob in [`editor/README.md`](crates/dsp-plugins/src/editor/README.md) is a worked example of both halves.
* **Consider the edge cases**, because the point is stable and reliable change rather than a change that demos.

And three that are specific to this project. Everything in the module READMEs is an application of one of them:

1. **Parameter space over preset lists.** Named sounds, hall, plate, tape, are *regions* in a continuous space and not separate algorithms. Where a named sound genuinely needs a different operator rather than different coefficients, say so explicitly instead of pretending a knob covers it.
2. **Measure, don't assert.** Every claim about decay or density gets a number from `dsp-measure`, and every claim about cost gets one from `dsp-bench`. "Sounds about right" is not a decay time, and decay is quoted per octave band, never broadband ([ADR-0023](docs/adr/0023-quote-decay-per-band.md)). Treat one measurement method or one capture as a hypothesis: several metrics here scatter by more than the effect being chased, so average over independent mode layouts ([ADR-0012](docs/adr/0012-measure-with-more-than-one-method.md)).
3. **One structure where one structure will do.** Duplicated signal paths are a last resort, and a mode needs a structural obstruction rather than a convenience to justify it ([ADR-0029](docs/adr/0029-what-is-allowed-to-be-a-mode.md)).

## Tests

A test owns the table it checks ([ADR-0018](docs/adr/0018-let-tests-own-their-tables.md)), and where the file goes is under Layout below.

Test names are sentences, `grain_in_the_loop_cannot_be_faked_outside_it`, and carry part of the documentation.

**Verify a new test by mutation.** Break the thing it covers and watch it fail. A test that passes for the wrong reason has happened here more than once.

A test should be internal-blind and test the envelope: the black box must do its job. Hold onto the interrogative, which is whether you are testing the code or testing a mock.

## Where a decision gets written

One copy of each fact, in the narrowest place that can hold it.

| Where | What belongs there |
| --- | --- |
| A folder's own `README.md`, beside its `mod.rs` | A decision about that module: what forced the choice, what was rejected, and the measurement that ruled it out. One `###` per decision, rewritten in place when a later decision supersedes it, with a closing **Retracted** section for figures that turned out to be artefacts and mechanisms that turned out to be wrong. A folder with no decisions of its own gets no README. Where a folder's record outgrows a shared page, the component gets its own folder. |
| `DEAD-ENDS.md`, beside that README | Ideas tried or argued to a conclusion, so nobody reaches for the same obvious improvement again. One `###` each: the idea, why it is closed with the measurement, the general lesson where there is one, and `**Re-run it with**` naming the bins. Retractions go here too. |
| [`docs/adr/`](docs/adr/README.md) | **Only** a decision governing more than one crate, or governing practice. Amended only by a later record that supersedes it. Titles state the decision without needing the project's vocabulary first. Reaching for a new ADR is the exception; the default home is the module README. |
| A GitHub issue | Everything not built yet, and the only place it is filed. |
| [`docs/experiments/`](docs/experiments/README.md) | What was **observed**, before it is a decision and sometimes never becoming one: a measurement against real material, dated, written once, arguing from a committed data file rather than a picture ([ADR-0076](docs/adr/0076-observations-are-recorded-before-they-become-decisions.md)). If it says what was *chosen* it is a README or an ADR; if it says what was *seen* it is a note. |
| [`README.md`](README.md) | The front page, for a player and for a new contributor. Not a place for a decision. |

**Documentation should not outweigh code.** Scope a module, class or function docstring to what that thing is, do not say the same thing on a class and on its method, and resist inflating the doc volume in every pull request. The tendency to over-index on internal documentation and internal unit tests is the specific failure to watch for. This rule keeps a record proportionate to the code it describes, so it does not reach `docs/experiments/`, which describes no code.

## Layout

**A crate root routes, and carries the crate's contract.** `lib.rs` holds the module header stating the rules for everything in the crate, the `pub mod` declarations, and a flat set of `pub use` re-exports. No logic. The flat re-export is what lets `dsp_core::Fdn` and `dsp_core::fdn::network::Fdn` both reach, so the tiers cost call sites nothing.

**A `mod.rs` routes too**, plus the paragraph orienting a reader in that folder. The code goes in sibling files, and a folder whose router has grown logic wants splitting. Two carry their module outright, `primitives/multitap/mod.rs` and `instrument/tank/mod.rs`, because each still fits in one file; that is the only reason either is allowed to.

**Where a component's record outgrows a shared page, the component gets a folder**: its `mod.rs`, its sibling code, its own `README.md` and its own `DEAD-ENDS.md`. `fdn/network/`, `effects/stereo_delay/`, `controls/character/`, `primitives/allpass/` and `primitives/multitap/` all went that way.

**Tests sit beside the code, in the crate.** Small ones stay in the module as `#[cfg(test)] mod tests`, which is most of `dsp-core`. Once they outgrow the file they move to a sibling `tests.rs` declared from the router as `mod tests;`, which is most of `dsp-plugins` and the two largest in the core. **Never a top-level `tests/` directory**: that is an integration test outside the crate, which cannot reach a private item and so cannot let a test own the table it checks.

**Lengths.** `rustfmt.toml` sets `max_width = 100` for the whole workspace and `cargo fmt --all` is the arbiter, so there is nothing to argue about in Rust. There is deliberately **no file-length lint**, and the longest files here are a four-figure sibling `tests.rs` and `instrument/presets.rs`, which is a table. Length is a smell rather than a rule: reach for a split when a file has started doing two jobs, not when it passes a number.

| Where | Bound |
| --- | --- |
| Rust | 100, by `rustfmt.toml`; run `cargo fmt --all` and stop thinking about it |
| A doc comment | the file's own bound, so 100 here |
| A module README or `DEAD-ENDS.md` | none; never hard wrapped, one paragraph is one line |
| An ADR | wrapped at 100, a legacy; match the file you are editing |

## Writing prose

How a comment, a README and a GitHub post are written is [`docs/STYLE.md`](docs/STYLE.md). It is part of the contract, and it is the page to open before writing any of the three.

## Issues

**A ticket is its GitHub issue number.** There is no prefix in front of it, so never invent an `R##`, `D##`, `S##` or `P##` for a new issue, a README, an ADR or a commit. A title says what the work is, and everything that cites the ticket writes the reference out in full, `mjcourte/reverb-lab#77`. Older prose carries a prefix from when that was the identifier; leave it where it stands as a record, and write the number when you add a citation.

```sh
gh issue list --search "zippering" --state all
```

**Labels are GitHub's defaults**, so `enhancement`, `bug`, `question`, `documentation`, `accessibility` and the rest of the stock set. Do not invent one. What kind of work an item is, and how settled it is, belong in the title and the body where they can be read; a bespoke label set is a second taxonomy to keep true, and the issue number above is already the thing everything else cites.

## Commits and pull requests

Commit messages are prose, present tense, stating what is now true, with the issue number in parentheses:

```text
The input chain no longer steps as diffusion leaves zero (#77)
```

The bare form is right only here: a commit belongs to the repository it lands in, so GitHub resolves `#77` against that repository. An issue or pull request body is read from elsewhere and writes the reference in full.

The subject stands on its own, in one clause, under 72 characters. A pull request inherits it and GitHub truncates it, so two statements joined by `and` or `, so` arrive as half a sentence that finishes in the body. The second statement goes in the body, or it is a second commit.

The body is short: what was wrong, what the figures say, what was tried and reverted, in a few lines each and bullets over paragraphs. Reasoning that wants more room than that belongs in the module README or the ADR, and the body cites it. It closes with a state line: `175 tests, 0 warnings, cargo doc clean, fmt clean`.

**Null results get committed with their reasoning**, so nobody reaches for the same obvious improvement again. A measurement that says no is a result.

Keep pull request descriptions short, and bullets over paragraphs. Design discussion belongs in the module README or the ADR, where it will still be readable in a year; a pull request thread will not be. When addressing a review comment, a thread reply carries the commit hash or nothing at all.

## Licensing of what you contribute

Which licence your change falls under depends only on where it lands:

* Anything in `crates/dsp-plugins` is **GPL-3.0-or-later**.
* Everything else, `dsp-core`, `dsp-measure`, `dsp-bench` and `xtask`, is **MIT OR Apache-2.0**.

By opening a pull request you agree to license your contribution under the licence of the crate it touches. [LICENSES.md](LICENSES.md) is the map, and says why the split exists.
