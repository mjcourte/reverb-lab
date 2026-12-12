# ADR-0015: Line counts are powers of two

**Status** Accepted · **Date** unknown, recorded 2026-12-12 · Was backlog R11

## Context

The plugin offered arbitrary line counts, and the proposal was to restrict them to 1, 2,
4, 8 and 16 to simplify the ring and pan arithmetic.

## Decision

Restrict them — but the stated reason was wrong, and the real one is different enough to be
worth recording.

## The stated justification was wrong

The proposal argued that uneven division of lines into rings reached the pan maths and
produced skew. It did not: `effective_groups` already guaranteed the group count divides
the line count, so the uneven case never arrived.

**The real benefit is that the reduction it performed was silent.** Six lines with four
rings gave three rings while the control still said four. Every expressible request is now
honoured exactly, and a test covers every density, ceiling and ring count.

## Alternatives

**Leave the enum alone and fix the spine.** Half the bug. The enum was the less important
half: the density spine snapped its own count to the nearest **even** number, so it
produced 6, 10, 12 and 14 regardless of what the enum offered. It snaps to a power of two
in log space now, and `set_max_lines` floors an awkward ceiling rather than accepting it.

## Consequences

`Mixer::new` still accepts any count up to `MAX_LINES` and is still tested at 6, 10, 12 and
14, because the core is a library and the restriction is a plugin-facing one. ADR-0002's
argument for a dense matrix leans on that; a butterfly would now cover everything a *user*
can select.

ADR-0009's five const-generic instantiations cover every reachable count because of this
decision. Two comments justified themselves with the pre-R11 counts and went stale.
