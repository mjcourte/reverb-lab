# ADR-0018: Let a test own the table it checks

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · Was backlog R14, R15

## Context

Two places in this project keep a table that has to stay in step with something else: the
per-parameter hover text, and the per-macro monotonicity checks. Both are the kind of list
that silently falls behind.

## Decision

Key the check on the thing itself, so a gap is a failing test rather than an omission
nobody sees.

Hover text is keyed on each parameter's own `name()` rather than passed in at the call
site, so `every_parameter_explains_itself` can walk `param_map()` and fail with the names
it cannot find.

Each macro exposes one `legs()` feeding two shared checks, `each_leg_moves_as_declared`
and `every_leg_stays_within`, so a new leg is covered by both as soon as it exists.

## Alternatives

**A macro trait, to remove the duplication between the three spines.** Rejected: there is
no polymorphic call site. The three have different target types and different `apply_to`
arity, so a trait would dispatch nothing. The duplication was in the *tests* — three
hand-written monotonicity loops, each spelling out every leg by hand with its own tolerance
convention — and that is what got shared.

**Inferring each leg's direction from the data.** Rejected: inference would pass a leg that
had reversed its meaning. Directions are declared, so a reversal is a failure.

## Consequences

The completeness check wrote its own table: run against an empty one it listed all 48
parameter names. It then fired unprompted when R18 added seven more, naming exactly the
gaps.

Verified by four mutations, all caught. The one that matters is a leg missing from the
table, which the hand-written tests ignored silently.

The limit is worth stating: the tooltip test proves the text exists, not that a tooltip
draws. Nothing here renders a glyph.
