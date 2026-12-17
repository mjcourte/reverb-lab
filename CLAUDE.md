# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## human preamble

- use fewer words when fewer words will do
- start all LLM authored Github prose with # Claude header, and avoid mutating any present text above it, which is my editorializing or summarizing.
- keep the code prose to a minimum
- dont repeat what the code is doing in comments
- keep commit messages and PR descriptions short. As short as possible. ADR discussion can live in ADR, PR messages are lost forever so not worth flooding the zone.s

## Commands

```powershell
cargo t                           # the whole suite: alias for `test --workspace --lib`
cargo test -p dsp-core mixer      # one module's tests (filters by name substring)
cargo test -p dsp-core -- --exact mixer::tests::every_line_count_and_scatter_is_orthogonal
cargo fmt --all                   # rustfmt.toml sets max_width = 100
cargo clippy --workspace --all-targets
cargo doc --workspace --no-deps   # intra-doc links are part of the bar; must be clean
```

Bundling the plugin:

```powershell
cargo xtask bundle dsp-plugins --release   # target/bundled/BitShop.{vst3,clap}
cargo xtask bundle-universal dsp-plugins --release   # one macOS bundle, both architectures
cargo xtask render [reverb] [1672x1080]     # editor.png for any of the Lab's columns
cargo xtask render delay [1120x1140]        # <name>.png for a front end's own panel (size optional)
cargo xtask background [1672x1080] [seed]   # regenerate the 2-bit background at any size
```

Measuring (the `dsp-measure` crate is a tool, not a library consumer — every claim about
the DSP is expected to come from it):

```powershell
cargo run --release -p dsp-measure -- --t60 2.0 --damping 6000   # IR, Schroeder EDC, per-band T60
cargo run --release -p dsp-measure -- --density-sweep            # the density macro's knees
cargo run --release -p dsp-measure -- --regions                  # all nine landmarks still distinct?
cargo run --release -p dsp-measure --bin topology                # mixing-matrix topologies
cargo run --release -p dsp-measure --bin presets                 # every named preset, per band
```

`src/bin/` holds thirty-four more single-purpose bins (`throb`, `ringing`, `matvec`,
`character`, `chain`, `chorus`, `diffusers`, `flange`, `cents`, `lfo`, `lofi`, `gate`,
`groupdelay`, `matrixmod`, `micropitch`, `decayspread`, `mono`, `plate`, `plex`, `presets`,
`megacross`, `phaser`, `ridge`, `ringpan`, `tank`, `taps`, `trem`, `zipper`, `bbd`,
`distribution`, `flutter`, `sidebands`, `spring`, `taproute`).
Always run these `--release`; debug-build DSP measurement is unusably slow.
Output goes to `out/`, which is gitignored.

Every test lives in a lib, so `--lib` is the whole suite and not a subset: no bin in
`dsp-measure` holds one, and plain `cargo test --workspace` differs only by building a
libtest harness for each of its thirty-six bins. Tests build at `opt-level = 2`, with the
checks still on; the reason is in `[profile.test]`.

While iterating, scope by package. `dsp-core` has no dependencies at all and the plugin's
GUI brings in about three hundred, so `cargo test -p dsp-core` is the cheap loop and a full
run is the expensive one.

There is no CI. "Clean" for a change means: tests pass, zero warnings, `cargo doc` clean, `fmt`
clean, and whichever measurement bins the change touches re-run and reported.

## Architecture

Three crates plus an xtask, with a deliberate dependency shape:

- **`crates/dsp-core`** — all DSP components, no dependencies at all. Every component is
  independent and knows nothing about the signal chain, with **one deliberate exception**:
  `instrument/engine.rs` *is* the chain, and its module header carries the signal-flow
  diagram. It lives here so that what a preset does can be measured (R53); everything else
  here stays a component. The six folders are tiers, and `crates/dsp-core/README.md` is the
  map: `primitives` → `effects`/`dynamics`/`fdn` → `controls` → `instrument`, with
  `instrument` the only tier that names a particular instrument. A `use` pointing down that
  list is expected; one pointing up wants an ADR (ADR-0054). The crate root re-exports the
  public types flat, so `dsp_core::Fdn` and `dsp_core::fdn::network::Fdn` are both reachable
  and call sites in the other crates use the short form.
- **`crates/dsp-plugins`** — the thirteen BitShop plugins (`nice-plug`, `nice-plug-egui`):
  Lab, Reverb, the four delays, Tremolo, Flutter, Micropitch, Modulation, Phaser, Spring and
  Ring, from one crate, one build and one bundle (ADR-0053). The package is `dsp-plugins` and the bundle is `BitShop`, which
  `bundler.toml` decides, and ADR-0055 says why those are two facts. Owns the parameters,
  the panels and the host contract. `src/` is four tiers in dependency order — `units` →
  `params` → `engine` → `front/`, one module per exported plugin — with
  `crates/dsp-plugins/README.md` the map; a `use` pointing up that list wants a reason, and
  the root re-exports flat so the tiers cost call sites nothing. It no longer decides the
  order of the stages, and no longer decides what a setting means to a component either
  (`dsp-core/src/instrument/README.md`). The presets live in the core; what is left here is
  `presets::Surface` — the range, divisions and link flags a resolved preset cannot carry — and
  the write-back that turns one into parameters. The Lab is the one front end that registers the
  whole parameter set; the other twelve each register a cut of it.
- **`crates/dsp-measure`** — IR capture and analysis. Depends on `dsp-core` only, which
  now includes the engine, so `--bin chain` measures the assembled instrument and not only its
  parts, and `--bin presets` plays every named preset, since a preset is a
  `dsp_core::Settings` the measure crate can load. The preset-note test still
  forbids measured figures rather than checking them: that flip needs a note to be parsed.
  `analysis/` takes buffers and returns figures and knows nothing above that; `instrument`
  is the part that knows this instrument, and `crates/dsp-measure/README.md` is the map.
  One `SAMPLE_RATE` and one `engine_for` serve every bin, so a figure's sample rate and
  engine recipe are each one fact rather than twenty.

- **`xtask`** — bundler; also renders the editor to a PNG without a host
  (`cargo xtask render`, R48). The frame itself is drawn
  by `dsp-plugins`'s `headless` and `raster` modules, which is also what lets a test
  check that every character the editor draws has a glyph.

### The central design claim

Delay and reverb are **one structure**, not two effects: an FDN whose mixing matrix is the
identity is a bank of independent delay lines; the same FDN with the matrix opened up is a
reverb. So "delay", "multi-tap/plex" and "reverb" are positions on one axis, and `Density` is the
control that walks it. Read ADR-0028, ADR-0029 ("what is allowed to be a mode") and the design
stance in the top-level `README.md` before proposing anything that adds a second signal path or
a mode switch — "one structure where one structure will do" is a stated rule, duplicated
paths are a last resort, and a mode needs a structural obstruction rather than convenience
to justify it.

### Core modules worth knowing

- `fdn/network/` — the feedback delay network: input diffusers, per-line delay →
  allpass chain → damping → gain, mixing matrix, per-line pan. `fdn.rs` is the network,
  `pan.rs` places each line in the image.
- `fdn/mixer.rs` — the feedback matrix `A`, generated from two parameters (scatter, rings) and never
  exposed element-wise, because element-wise control costs the losslessness guarantee
  (`fdn/README.md`, which also carries the matvec dispatch and the angle table). Orthogonal at
  every setting, so sweeping it cannot change the mean decay rate; all decay comes from the
  explicit per-line gain.
- `effects/stereo_delay/` — a complete stereo delay in front of the FDN, so turning the late level to
  zero leaves a usable delay. `delay.rs` is the effect.
- The three macros, each one axis driving several settings with **staged** (not parallel) knees:
  `controls/density.rs` (`DensitySpine`), `controls/character/` (`CharacterSpine`, flavour + amount, blocks placed
  *inside* the feedback loop; `spine.rs` is the axis, `block.rs` the chain and its order, and the
  rest is one file per device,
  all of it in `controls/character/README.md`), `controls/tone.rs` (decay colour; in-loop damping
  floors at 7 kHz or the tail throbs). There is intentionally no `Macro` trait; shared behaviour
  lives in test helpers in `controls/checks.rs` (ADR-0015-era decision, see its header).
- `instrument/regions.rs` — nine named landmarks (Slapback … Cathedral) as *volumes* in a continuous space,
  not presets. Decay is deliberately not an axis of `Coord`. A name is only earned if it measures
  differently from its neighbours; `--regions` checks that.

### Real-time constraints

`dsp-core`'s crate header is the contract: no allocation, locking, or panicking paths inside
`process`; allocation happens in `Reverb::prepare`, off the audio thread. Block-oriented APIs are
the primary ones — per-sample APIs exist for clarity and reference, not the fast path. Denormals
are the caller's responsibility at the boundary (`DenormalGuard` for the duration of the
callback). `panic = "unwind"` in the release profile is deliberate: aborting would take the DAW
down.

Two build targets, 64-bit x86 and arm64, each given its level by its own
`[target.'cfg(target_arch = ...)']` block in `.cargo/config.toml` rather than by `[build]`,
which would apply one architecture's level to both. x86 is `x86-64-v3` and **never**
`target-cpu=native` — a native build on an AVX-512 host crashed a Comet Lake machine on
`vcvtusi2ss`. ADR-0025. arm64 names no level, because the AArch64 baseline already has NEON
and FMA. `DenormalGuard` reaches both: FTZ and DAZ in MXCSR, FZ in FPCR. It buys 1.39-1.54x
on x86 and nothing at all on arm64, which `crates/dsp-core/README.md` measures.

## Conventions that are enforced socially, not by tooling

These are unusual and strongly held; violating them will be the main source of rework.

**Measure, don't assert.** Every claim about decay, density or cost gets a number from
`dsp-measure`. "Sounds about right" is not a decay time. Quote decay **per octave band**,
never broadband (ADR-0023). Treat a single measurement method, or a single capture, as a
hypothesis — several metrics here scatter by more than the effect being chased, so average over
independent mode layouts (ADR-0012, and the R23 null result in `controls/README.md` for how this
goes wrong).

**Comments carry only what the code cannot** (ADR-0011). Say what is true and unobvious: a fact
about the world, a mistake that would otherwise recur, a reason the obvious alternative is wrong.
Diagrams, equations and citations earn their space and should not be trimmed — written so they
cannot rot (name the constant, not its value). **Measured figures do not belong in doc comments**;
they belong in `dsp-measure` and `README.md`, which regenerate them. Trimmed reasoning goes to
the folder's own `README.md`, and the comment becomes a sentence plus a path.

**A comment cites a README by path, not a decision by number.** Same folder, `` `README.md` ``;
another folder in the same crate, a relative path such as `` `../primitives/allpass/README.md` ``;
another crate, a crate-rooted path such as `` `dsp-core/src/controls/README.md` ``. Never a
markdown link in a doc comment, because a relative link resolves to nothing in rustdoc output. An
`ADR-NNNN` citation means one of the dozen central records and nothing else, which is what makes
the two forms tell apart at a glance.

**Documentation layout**, with one copy of each fact:

- `README.md` — the front page: what it is, how to play it, the regenerable measured tables.
- **A folder's own `README.md`**, beside its `mod.rs` — where a decision about that module
  lives: what forced the choice, what was rejected, and the measurement that ruled it out. One
  `###` section per decision, rewritten in place when a later decision supersedes it, and a
  closing **Retracted** section for figures that turned out to be artefacts and mechanisms that
  turned out to be wrong. A folder with no decisions of its own gets no README. Where a folder's
  record outgrows a shared page, the component gets its own folder: its `mod.rs`, its
  `README.md`, its closed ideas.
- **`DEAD-ENDS.md`**, beside that README — the ideas tried or argued to a conclusion, so nobody
  reaches for the same obvious improvement again. One `###` per entry: *the idea*, *why it is
  closed* with the measurement, the general lesson where there is one, and `**Re-run it with**`
  naming the bins. Retractions go here too. A folder with nothing closed has no such file.
- `docs/adr/` — **only** a decision governing more than one crate, or governing practice. A dozen
  records; format and index are in `docs/adr/README.md`, and new records go in that index. Written
  once and amended only by a later record that supersedes it. Titles must state the decision
  without needing the project's vocabulary first. Reaching for a new ADR is the exception: the
  default home for a decision is the module README.
- **GitHub issues** — everything not built yet, and the only place it is filed. Tickets keep their `R##`, `D##`,
  `S##` and `P##` identifiers as the issue's **title prefix**, because the code, the module
  READMEs, the ADRs and the commit messages all cite them; the issue *number* is not the identifier and
  the two do not line up. Find one with `gh issue list --search "R22 in:title" --state all`.
  Two axes, both labels. The **state** says how settled an item is: `ready` (design question
  settled and the validating measurement already exists), `stretch` (wanted, not next), or
  `design-note` (asked and answered, closed as not planned). The **epic** says what kind of
  work it is — `epic: editor`, `epic: modules`, `epic: algorithmic` — each with a tracking
  issue carrying its own reasoning, plus `epic: performance`, which sits outside the epics
  because a speed-up is not an enhancement to what the thing does. Label a straddler with the
  epic owning most of its work and say in the issue where the rest lives.
- **`CONTRIBUTING.md`** — this page's conventions, cut down for a contributor who is not an
  agent. A rule changed here is changed there.

**Tests own the tables they check** (ADR-0018) and live in `#[cfg(test)] mod tests` in the module
they test; there are no `tests/` directories. Test names are sentences
(`grain_in_the_loop_cannot_be_faked_outside_it`) and carry part of the documentation. Verify a new
test by mutation — a test that passes for the wrong reason has happened here more than once.

**Commit messages are prose essays**, present tense, stating what is now true, with the ticket in
parentheses: `The input chain no longer steps as diffusion leaves zero (R24)`. The body explains
what was wrong, what was measured (with figures), what was tried and reverted, and what the ticket
now says; it closes with the state line (`175 tests, 0 warnings, cargo doc clean, fmt clean`). Null results get committed with their reasoning, so nobody
reaches for the same obvious improvement again.
