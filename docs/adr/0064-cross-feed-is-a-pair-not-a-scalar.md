# ADR-0064: Cross-feed is a pair, because the sides need not agree

**Status** Accepted · **Date** 2026-12-15

## Context

`StereoDelay` fed the two lines from each other through one number:

```rust
let cf = self.crossfeed;
let direct = 1.0 - cf;
self.lines[0].write(in_l[k] + f0 * direct + f1 * cf);
self.lines[1].write(in_r[k] + f1 * direct + f0 * cf);
```

which is the matrix `[[1-c, c], [c, 1-c]]` — symmetric by construction, so it has exactly two
behaviours at its ends: the sides stay apart, or they swap. Between them it mixes.

## Decision

Two numbers, one a side. `crossfeed[0]` is how much of the *other* line the left is written
from; `crossfeed[1]` the same for the right. `set_crossfeed` sets both, so every existing
caller is unchanged and the instrument keeps one axis.

## Consequences

The reach: at `(0, 1)` the left is written from its own repeats and the right from the
left's, so the left circulates and the right carries that same train a lap behind it with
none of its own. No symmetric setting reaches that — the symmetric matrix can give the sides
different *decays* (its side eigenvalue is `1 - 2c`), but it cannot give one side a train and
the other an echo of it. `One Way Cross` is that layout.

The safety argument is unchanged, and the reason is worth stating because it is why the
generalisation was cheap. Each side's written gain is still `(1 - c) + c == 1` times its own
feedback, so the stability criterion was never a property of the matrix being symmetric: it
is a property of each *row* summing to one, which a pair preserves. A corollary worth knowing
when reaching for an effect this cannot give: because the rows sum to one, no setting makes a
signal leave the pair and vanish. A train that crosses once and is gone is not reachable, and
should not be looked for here.

The instrument does not get the pair. `Settings` carries one `crossfeed` and resolves it to
`(c, c)`; an asymmetric figure is something the Dual Delay's panel offers and the Lab does
not, which is the first control to sit that way round.
