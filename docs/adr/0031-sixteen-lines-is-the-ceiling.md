# ADR-0031: Sixteen lines is the ceiling, and density comes from diffusion rather than more of them

**Status** Accepted · **Date** recorded 2026-12-12 · Moved from the retired design document

## Context

`MAX_LINES` is 16 and storage is always allocated for that many. The question the design
document left open was whether a convincing tail needs more, since the obvious answer to a
thin reverb is another handful of lines.

## Decision

Sixteen, and no mechanism for more.

Eight is the usual minimum for a convincing tail and sixteen is where most commercial FDNs
sit. Past sixteen the returns fall off faster than the cost, and memory is not what stops
it — sixteen lines of 100 ms at 48 kHz is about 300 KB.

What stops it is two things. More lines make the delay-length distribution harder to tune,
since every length has to stay distinct and mutually prime. And very long decays need
*longer* lines rather than *more* of them to satisfy Jot's mode-density bound, which is a
statement about total delay (`util::min_total_delay_secs`), not about line count.

**So if sixteen lines sound thin, the fix is nested allpass diffusion inside each line, not
thirty-two lines.** A bare 16-line FDN sounds grainy and slightly metallic; a Dattorro plate
sounds lush with four lines, and the difference is the allpasses. Per-line diffusion buys
more perceived density per CPU cycle than line count does.

## Alternatives

**Raise the ceiling to 32 and let the macro use them.** Rejected on the above, and the
rings measurement later made the case stronger than the argument was: at sixteen lines,
echo density is flat to within noise at every ring count, and sixteen groups of one line —
sixteen parallel combs with no inter-line mixing whatsoever — measures the same density as
one fully mixed ring of sixteen. Density is made by the per-line allpasses, not by how many
lines exchange energy, so buying density with line count is buying the wrong thing.

## Consequences

ADR-0013 raised the per-line allpass count to four on exactly this reasoning, and
ADR-0015's restriction to powers of two means the reachable counts are 1, 2, 4, 8 and 16,
which is what ADR-0009's const-generic instantiations cover.

The ceiling is a CPU budget rather than a sound control: `Lines (Max)` caps what the
density macro may use, and the macro still makes its whole journey within whatever cap is
set (ADR-0005).

## Evidence

The rings table in the engineering log, under "Rings": normalised echo density at 1, 2, 4,
8 and 16 groups over sixteen lines, flat within noise, with L/R correlation as the thing
that actually moves. "How many allpasses per line? Four, measured" is the other half.
