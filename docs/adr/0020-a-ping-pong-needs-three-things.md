# ADR-0020: A ping-pong needs three things at once

**Status** Accepted · **Date** unknown, recorded 2026-12-12

## Context

The stereo delay had cross-feed and could be fed a mono source, and still would not
ping-pong.

## Decision

Alternation requires all three of: a mono source, feedback that goes **across** rather
than to itself, and the signal entering **one side** to begin with. The third was missing,
so symmetric input made the two lines identical and the result was mono.

`Delay Input` supplies it, and a test asserts repeats alternate sides one delay apart.

## Consequences

Drop any one of the three and it stops alternating, so each is checked separately. That is
also why the explanation is worth stating once: it is the kind of thing that looks like a
bug in cross-feed when it is a bug in routing.

## Two bugs in ring separation, same shape

Both found by the isolation test, and both invisible to a level or decay measurement:

* The **side** component was injected undiffused, on the reasoning that the side path only
  needs to carry difference information. It cannot cancel against a time-smeared mid, so it
  bled at -4.4 dB. An identical second diffuser chain — identical coefficients, which the
  cancellation depends on — puts it below -120 dB.
* **Contiguous** rings gave one side all the short delays and the other all the long ones,
  a 1.69x level difference. Strided rings bring it to 5 %.

## Consequences for rings

The rings topology's own recorded prediction was wrong and is worth keeping as such: it
predicted density would change with the group count. Density is flat across group counts,
because the per-line allpasses make the density, not the mixer. What rings change is the
stereo image, and they narrow it with more of them — L/R correlation 0.355 at one ring
against 0.596 at eight.

## Evidence

`reverb-measure --bin ringpan` and the cross-feed eigenvalue tests in `stereo_delay.rs`,
which carry the mid/side argument: mid is untouched by cross-feed at any amount, side is
destroyed at exactly 0.5, and at 1.0 the matrix is a permutation and so orthogonal again.
