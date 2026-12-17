# Contributing

Contributions are welcome. The conventions here are unusual and strongly held, and violating them is the main source of rework, so this page is worth the five minutes.

[`CLAUDE.md`](CLAUDE.md) is the long form of everything below, written for an agent but true for a human. The module READMEs are the record of what has already been decided and why; read the one beside the code you are changing before you change it.

## Three design rules

Everything in the module READMEs is an application of one of these.

1. **Parameter space over preset lists.** Named sounds, hall, plate, tape, are *regions* in a continuous space and not separate algorithms. Where a named sound genuinely needs a different operator rather than different coefficients, say so explicitly instead of pretending a knob covers it.
2. **Measure, don't assert.** Every claim about decay, density or cost gets a number from `dsp-measure`. "Sounds about right" is not a decay time, and decay is quoted per octave band, never broadband ([ADR-0023](docs/adr/0023-quote-decay-per-band.md)). Treat one measurement method or one capture as a hypothesis: several metrics here scatter by more than the effect being chased, so average over independent mode layouts ([ADR-0012](docs/adr/0012-measure-with-more-than-one-method.md)).
3. **One structure where one structure will do.** Delay, multi-tap and reverb are the same machine at different settings ([ADR-0028](docs/adr/0028-the-continuum-is-one-matrix-parameter.md)). Duplicated signal paths are a last resort, and a mode needs a structural obstruction rather than a convenience to justify it ([ADR-0029](docs/adr/0029-what-is-allowed-to-be-a-mode.md)).

## The loop

```
cargo test -p dsp-core        # the cheap loop
cargo t                       # the whole suite: test --workspace --lib
cargo fmt --all
cargo clippy --workspace --all-targets
cargo doc --workspace --no-deps
```

Scope by package while iterating. `dsp-core` has no dependencies at all and the plugin's GUI brings in about three hundred, so the first line is seconds and a full run is not. Every test lives in a lib, so `--lib` is the whole suite rather than a subset.

**There is no CI.** The bar is yours to meet before you open a pull request, and "clean" means all five of: tests pass, zero warnings, `cargo doc` clean, `fmt` clean, and whichever measurement bins your change touches re-run and the figures reported in the pull request. Always run a measurement bin `--release`; debug-build DSP measurement is unusably slow.

## Tests

Tests live in `#[cfg(test)] mod tests` in the module they test. There are no `tests/` directories, and [ADR-0018](docs/adr/0018-let-tests-own-their-tables.md) is why a test owns the table it checks.

Test names are sentences, `grain_in_the_loop_cannot_be_faked_outside_it`, and carry part of the documentation. **Verify a new test by mutation**: break the thing it covers and watch it fail. A test that passes for the wrong reason has happened here more than once.

Keep tests internal-blind where you can. The question to hold onto is whether you are testing the code or testing a mock.

## Where a decision gets written

One copy of each fact, in the narrowest place that can hold it.

| Where | What belongs there |
| --- | --- |
| A folder's own `README.md`, beside its `mod.rs` | A decision about that module: what forced the choice, what was rejected, the measurement that ruled it out. One `###` per decision, rewritten in place when superseded, with a closing **Retracted** section for figures that turned out to be artefacts. A folder with no decisions of its own gets no README. |
| `DEAD-ENDS.md`, beside that README | Ideas tried or argued to a conclusion, so nobody reaches for the same obvious improvement again. One `###` each: the idea, why it is closed with the measurement, the general lesson, and `**Re-run it with**` naming the bins. |
| [`docs/adr/`](docs/adr/README.md) | **Only** a decision governing more than one crate, or governing practice. A dozen records. Reaching for a new ADR is the exception; the default home is the module README. |
| A GitHub issue | Everything not built yet. |
| `README.md` | The front page, for players and for new contributors. Not a place for a decision. |

**Measured figures do not belong in doc comments.** They belong in `dsp-measure` and in the READMEs that regenerate them, because a figure in a comment rots silently. Write a comment so that it cannot: name the constant, not its value.

A comment cites a README by path and a decision by number. Same folder, `` `README.md` ``; another folder, a relative path such as `` `../primitives/allpass/README.md` ``; another crate, a crate-rooted path such as `` `dsp-core/src/controls/README.md` ``. Never a markdown link in a doc comment, because a relative link resolves to nothing in rustdoc output. `ADR-NNNN` means one of the dozen central records and nothing else.

Say what the code cannot: a fact about the world, a mistake that would otherwise recur, a reason the obvious alternative is wrong ([ADR-0011](docs/adr/0011-comments-carry-what-code-cannot.md)). Diagrams, equations and citations earn their space. Documentation should not outweigh code, and a docstring on a class and on its method saying the same thing is one too many.

## Issues

A ticket's `R##`, `D##`, `S##` or `P##` prefix is its **identifier**, carried in the issue title, because the code, the module READMEs, the ADRs and the commit messages all cite it. The issue *number* is not the identifier and the two do not line up:

```
gh issue list --search "R22 in:title" --state all
```

Two axes, both labels. **State** says how settled an item is: `ready` (design question settled and the validating measurement already exists), `stretch` (wanted, not next), `design-note` (asked and answered, closed as not planned). **Epic** says what kind of work it is: `epic: editor`, `epic: modules`, `epic: algorithmic`, each with a tracking issue carrying its own reasoning, plus `epic: performance`, which sits outside the epics because a speed-up is not an enhancement to what the thing does.

## Commits and pull requests

Commit messages are prose, present tense, stating what is now true, with the ticket in parentheses:

```
The input chain no longer steps as diffusion leaves zero (R24)
```

The body explains what was wrong, what was measured with figures, what was tried and reverted, and what the ticket now says. It closes with a state line: `175 tests, 0 warnings, cargo doc clean, fmt clean`.

**Null results get committed with their reasoning**, so nobody reaches for the same obvious improvement again. A measurement that says no is a result, not a wasted afternoon.

Keep pull request descriptions short, and bullets over paragraphs. The discussion belongs in the module README or the ADR, where it will still be readable in a year; a pull request thread will not be.

## The real-time contract

`dsp-core`'s crate header is the contract and is short. No allocation, locking or panicking path inside `process`; allocation happens in `prepare`, off the audio thread. Block-oriented APIs are the fast path and per-sample ones are reference implementations. Denormals are the caller's responsibility at the boundary. `panic = "unwind"` in the release profile is deliberate, because aborting would take the DAW down.

A `use` pointing down the tier list, `primitives` → `effects`/`dynamics`/`fdn` → `controls` → `instrument`, is expected; one pointing up wants an ADR ([ADR-0054](docs/adr/0054-the-component-crate-is-named-for-what-it-is-and-its-folders-are-a-dependency-order.md)).

## Licensing of what you contribute

The repository is split, and which licence your change falls under depends only on where it lands:

* Anything in `crates/dsp-plugins` is **GPL-3.0-or-later**.
* Everything else, `dsp-core`, `dsp-measure` and `xtask`, is **MIT OR Apache-2.0**.

By opening a pull request you agree to license your contribution under the licence of the crate it touches. [LICENSES.md](LICENSES.md) is the map, and the README's Licensing section says why the split exists.
