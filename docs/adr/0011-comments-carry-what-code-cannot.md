# ADR-0011: Comments carry only what the code cannot

**Status** Accepted · **Date** 2026-12-12 · Closes backlog R12

## Context

Doc comments had grown into essays — module headers of 40 to 50 lines, function docs
longer than the functions. Three properties make that actively harmful rather than merely
verbose:

* **Nothing checks prose.** Stale code fails to build; a stale comment is read and
  believed. It misleads a human and an agent equally, and an agent has no instinct that
  the comment might be the thing that is wrong.
* **It is read far more often than written.**
* **Volume hides the load-bearing lines.** A reader who has learned that most of a header
  is restatement stops reading the part that was not.

## Decision

A comment carries what the code cannot: a fact about the world, a mistake that would
otherwise recur, or a reason the obvious alternative is wrong. Everything else is left to
the code and the test names.

Three things earn their space in a header and are not trimmed:

* **Diagrams** — a signal path is quicker to see than to read, and costs mostly whitespace.
* **Equations** — the compressed form of what the code spells out.
* **Citations** — the code cannot contain its own source.

Write all three so they cannot rot: name the constant rather than its value, and the
identity rather than the number it produces.

Measured figures are the opposite case. They belong in `reverb-measure` and the README,
which regenerate them. A table pasted into a doc comment is a number with nothing keeping
it honest.

## Consequences

Trimmed reasoning needs somewhere to go, which is why this archive exists. A comment that
would have been a paragraph becomes a sentence and an ADR number.

The first pass removed only about 4 % of the prose, and the headline result was not volume
at all: it found five claims that had silently stopped being true.

* The FDN structure diagram said `allpass x2` after R16 made it four. Now names
  `DIFFUSERS_PER_LINE` instead of a number.
* The density spine's staging diagram showed line counts of 6, 10 and 14, which R11 made
  unreachable, and a modulation depth of 1.8 ms where `MAX_MOD_DEPTH_MS` is 0.5.
* The micropitch header's splice table was computed with a 42.7 ms window when
  `WINDOW_MS` is 50 — every figure in it wrong by a sixth. Replaced by the identity
  `interval = window / |1 - ratio|` and a window-independent ratio, neither of which can
  drift.
* The micropitch header also contained an unfinished sentence that flatly contradicted
  the line after it, left behind by an earlier correction.
* The mixer header justified a dense matrix by a user-facing line count that R11 had
  removed, claimed the matvec "vectorises perfectly" when ADR-0009 found it was not
  vectorising at all, and described the delay reads as "scattered cache lines" when
  ADR-0010 found them to be linear streams.

Every one of those read as authoritative. That is the cost the rule is paying down.

## Evidence

`cargo test --workspace` stayed at 162 throughout, which is the check that the trimming
removed no claim a test depended on — and also the limit of that check, since nothing
tests prose. The remaining volume is mostly inline comments in `fdn.rs`,
`stereo_delay.rs` and the plugin, which this pass did not reach.
