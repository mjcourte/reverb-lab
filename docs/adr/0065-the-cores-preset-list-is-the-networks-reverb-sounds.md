# ADR-0065: The core's preset list is the network's reverb sounds, so a circulating delay left it

**Status** Accepted · **Date** 2026-12-15 · **Amends** [ADR-0047](0047-an-application-is-a-view-not-a-product.md) and [ADR-0053](0053-the-plugin-becomes-a-suite-of-front-ends.md) (both of which rest part of their argument on `Circulating Delay` being a delay-family preset that runs on the network), and [ADR-0062](0062-the-delay-is-a-chain-over-the-stereo-delay.md) (which records that preset as not coming across)

## Context

`Circulating Delay` was a preset in `dsp_core`'s list with `delay_level: 0.0` and
`late_level: 1.0` — a delay made entirely of the feedback network, at eight lines and a
ping-pong ring with one injection point. It was there to demonstrate ADR-0028's claim in a
single click: an FDN wired that way *is* a multi-tap delay, so delay and reverb are one
structure.

It also made that list hard to describe. Three ADRs rest part of their argument on it, and
a test had to say in a comment that a preset's family is deliberately not derivable from its
levels, because this one preset was a delay with its delay silent.

## Decision

The core's preset list is what the **network** does, which is reverb sounds. A circulating
delay is a delay sound, so it leaves the list, and the figure ships as the Multitap Delay's
`Circulating` preset instead.

More generally, where a preset wanted both halves — a delay and a tail — the tail is now the
Reverb plugin placed after the delay in the host, rather than a `late_level` inside one
preset. That is what makes a plugin suite a suite.

## Consequences

The claim it demonstrated is unaffected, and is now demonstrated from the other side. It was
an FDN behaving like a multi-tap delay; it is a multi-tap delay making the same sound, and
`circulating_walks_the_field_instead_of_decaying_in_place` is where that is checked. What
makes it circulate rather than repeat is that every tap feeds the loop, so the recirculated
signal is a different mixture on each pass and is re-placed in the image — which is exactly
the property issue #25 measured as missing when only the base read is fed back.

`Dual Mono Delay` came the other way for the same reason. It was held back from the Dual
Delay because it asks for a tail as well, and under this record the tail is a separate
plugin, so the delay half ships as a Dual Delay preset. Its feedback pair, 0.6 and 0.682 at
500 ms and 375 ms, turned out to be `0.6 ^ (375 / 500)` written down — which is what Link
Feedback computes, so the preset now states the rule rather than the number.

Two things got simpler. `Settings`'s levels no longer carry a delay-family preset with its
delay silent, so a reader can take the list at face value. And the Lab's `LateGroup` and
`EarlyGroup` keep their controls on their own merits rather than on one preset's needs: the
Lab is the whole parameter set, and a ring is still something the network can be wired into
whether or not a preset ships pointing at it.
