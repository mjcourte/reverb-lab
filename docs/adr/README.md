# Architecture decision records

One file per decision, numbered, written once and then amended only by a later record that supersedes it. The point is that **a decision's reasoning outlives the code that embodies it**: when a module is rewritten, the rejected alternatives and the measurements that ruled them out are exactly what the next person needs and exactly what a diff destroys.

**This archive holds only the decisions that govern more than one crate, or that govern practice.** A decision about one module is a section in that module's own `README.md`, beside its `mod.rs`, so a reader meeting a citation in the code stays in the folder they are already in. Those pages carry what an ADR carries: context, decision, alternatives and the evidence.

A module's closed ideas live beside it in **`DEAD-ENDS.md`**, one entry each as *the idea*, *why it is closed*, the general lesson where there is one, and the bin to re-run it with, closing with a **Retracted** section for figures that turned out to be artefacts. The README says what is there and how it works; the dead-ends file is the signpost that stops an exhausted idea being tried again. A folder with nothing closed has no such file.

The trade is stated once, because it is real. An ADR is written once and amended only by a successor, so a reversal leaves both records standing and a reader can see the turn. A module README is rewritten in place, so a reversal overwrites the reasoning it reverses. `Retracted` and `git log` are what stand in for that.

The numbers are not renumbered and the gaps are not reused. A number names a decision for as long as the code cites it, and the records that left are in this directory's history.

## Format

```
# ADR-NNNN: <decision, as a statement>

Status, Date, Supersedes / Superseded by
## Context      — what forced a choice
## Decision     — what was chosen
## Alternatives — what was rejected, and the evidence
## Consequences — what this costs, including what it rules out
## Evidence     — the bin, test or measurement that holds it up
```

Measured figures belong in `dsp-measure` and the READMEs, which regenerate them. An ADR quotes a figure only where the code that produced it is gone, and says so.

## Index

A title should say the decision without needing the project's vocabulary first.

| No. | Decision | Status |
|---|---|---|
| [0011](0011-comments-carry-what-code-cannot.md) | Comments carry only what the code cannot | Accepted |
| [0012](0012-measure-with-more-than-one-method.md) | Treat a single measurement method as a hypothesis, not a result | Accepted |
| [0015](0015-line-counts-are-powers-of-two.md) | Line counts are powers of two | Accepted |
| [0018](0018-let-tests-own-their-tables.md) | Let a test own the table it checks | Accepted |
| [0021](0021-depend-on-published-crates.md) | Depend on published crates, not a git branch | Accepted |
| [0023](0023-quote-decay-per-band.md) | Quote decay per octave band, never broadband | Accepted |
| [0025](0025-name-the-instruction-set-in-the-artifact.md) | Build for an explicit instruction set, and name it in the artifact | Accepted |
| [0028](0028-the-continuum-is-one-matrix-parameter.md) | Delay and reverb are one structure, separated by density | Accepted |
| [0029](0029-what-is-allowed-to-be-a-mode.md) | What is allowed to be a mode | Accepted |
| [0051](0051-an-advanced-module-exposes-the-feedback-matrix.md) | An advanced module exposes the feedback matrix, normalised so it cannot diverge | Proposed |
| [0053](0053-the-plugin-becomes-a-suite-of-front-ends.md) | The plugin becomes several plugins over one core, and a preset belongs to one of them | Accepted, in part superseded by 0077 |
| [0054](0054-the-component-crate-is-named-for-what-it-is-and-its-folders-are-a-dependency-order.md) | The component crate is named for what it is, and its folders are a dependency order | Accepted |
| [0055](0055-the-plugin-crate-is-named-for-the-collection-it-is-and-the-bundle-for-the-product.md) | The plugin crate is named for the collection it is, and the bundle for the product | Accepted |
| [0076](0076-observations-are-recorded-before-they-become-decisions.md) | Record an observation before it is a decision, in a dated lab note | Accepted |
| [0077](0077-a-plugin-offers-every-preset-it-plays-the-same-as-its-home.md) | A plugin offers every preset it plays the same as the plugin that owns it | Accepted |

## Where the rest went

| Page | Subject |
|---|---|
| [`dsp-core/src/fdn/README.md`](../../crates/dsp-core/src/fdn/README.md) | the network, the mixing matrix, the line count, the decay calibration |
| [`dsp-core/src/primitives/multitap/README.md`](../../crates/dsp-core/src/primitives/multitap/README.md) | taps, tap sends, tap spacing, tap routing |
| [`dsp-core/src/primitives/README.md`](../../crates/dsp-core/src/primitives/README.md) | the filter, the follower, the delay line, the LFO, the clock mapping |
| [`dsp-core/src/primitives/allpass/README.md`](../../crates/dsp-core/src/primitives/allpass/README.md) | the three allpass forms, fractional diffuser delays |
| [`dsp-core/src/effects/README.md`](../../crates/dsp-core/src/effects/README.md) | micropitch, phaser, ring mod, tremolo, spring |
| [`dsp-core/src/effects/stereo_delay/README.md`](../../crates/dsp-core/src/effects/stereo_delay/README.md) | the stereo delay, ping-pong, cross-feed, a delay's diffusion |
| [`dsp-core/src/dynamics/README.md`](../../crates/dsp-core/src/dynamics/README.md) | the limiter, the ducker, the swell, the gate |
| [`dsp-core/src/controls/README.md`](../../crates/dsp-core/src/controls/README.md) | the density and tone macros, the brightness axis |
| [`dsp-core/src/controls/character/README.md`](../../crates/dsp-core/src/controls/character/README.md) | flavour and amount, and each device on the axis |
| [`dsp-core/src/instrument/README.md`](../../crates/dsp-core/src/instrument/README.md) | the chain, presets, regions, freeze |
| [`dsp-core/src/instrument/tank/README.md`](../../crates/dsp-core/src/instrument/tank/README.md) | the pair of amplifier stages a tank sits between |
| [`dsp-plugins/README.md`](../../crates/dsp-plugins/README.md) | the control surface's tiers, the density limiter, user presets |
| [`dsp-plugins/src/editor/README.md`](../../crates/dsp-plugins/src/editor/README.md) | the knob, the panel, the window size, the meters |
| [`dsp-plugins/src/front/README.md`](../../crates/dsp-plugins/src/front/README.md) | which front end exists and why, plus a page for each |
| [`dsp-plugins/src/front/flutter/README.md`](../../crates/dsp-plugins/src/front/flutter/README.md) | an oscillator inside a compressor's detector |
| [`dsp-measure/README.md`](../../crates/dsp-measure/README.md) | what each figure is, how it is defined, and the bin that prints it |
