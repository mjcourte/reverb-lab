# 0056. A phaser needs a second kind of allpass, and the modulation plugin carries two structures

Accepted. Amends [ADR-0053](0053-the-plugin-becomes-a-suite-of-front-ends.md), which planned this front end FDN-backed.

## Context

ADR-0053 named a Modulation front end and settled what would be behind it: the network, on
R73's finding that its chorus measures at six voices and 21 cents against the stereo delay's
one a side and 12.5. It also recorded, in the same breath, that the network cannot reach a
flange — `--bin flange` reads the Flange preset at 0.983 comb coherence against the network's
best case of 0.697 at 13.87 ms, a resonator rather than a flange — and left the Flange preset
with the delay.

What neither record asked is whether the suite can reach a **phaser** at all. The answer is
that nothing in `dsp-core` could. `primitives::allpass` held one allpass and it was
Schroeder's, which is a delay line: its notches are set by a length, so they sit evenly at
`fs/M` and there are hundreds of them. `Biquad` offered high-pass, low-pass and band-pass and
no allpass form. A phaser's notches are a handful, placed by where a phase crosses an odd half
turn, and swept by moving that crossing. No tuning of what existed produces them.

## Decision

**A first-order allpass joins the Schroeder one, and the module says which is which.**
`primitives::allpass` becomes a module of two files, `schroeder.rs` and `lattice.rs`, holding
`SchroederAllpass` and `LatticeAllpass`. "Allpass" alone named two things once there were two,
so each carries the name of the man who derived it or of the structure that realises it.

`LatticeAllpass` is `H(z) = (z^-1 - k) / (1 - k z^-1)`, run as the one-multiplier lattice. Two
sections are half a turn at the break frequency and half a turn against the dry cancels, so
`2n` sections summed with their own input give `n` notches and sweeping the break walks them.

**`effects::phaser` is the cascade**, with feedback bounded by the cascade being allpass:
`W = X / (1 - g H)` and `|1 - g H| >= 1 - g`, so any `g` below unity is stable whatever the
stage count or sweep position, at a resonant peak of `1 / (1 - g)`.

**The Modulation front end is a chain over the core carrying both structures**, sweep then
phase, not a view of `Engine` and not FDN-backed. Each block has a setting that is the input
and nothing else, so neither is in the other's way.

**It ships with no presets.** The Chorus, Flange and Dimension presets in the core are
`Settings` for `Engine`, and ADR-0053 requires they be re-cut per front end rather than
re-tagged. Re-cutting needs `PresetId` and `Surface` to say what a preset means for a front
end that is not a view of the engine, which no front end has had to answer. Tremolo and
Micropitch ship without presets for the same unanswered question (R91).

## Alternatives

**Reach a phaser by tuning what exists.** Ruled out by what the structures are, and measured
from both sides. `--bin phaser` reads the cascade at 0.35 to 0.42 comb coherence across every
stage count, against the Flange preset's 0.983 on the same figure at the same window. A comb
and an allpass cascade do not reach each other, so this is the structural obstruction
ADR-0029 requires before a second path is allowed.

**A second-order allpass section per notch.** It would give one section per notch and a `Q`
to set how fast the phase swings. Rejected for now: the units worth copying are first-order
cascades, and a `Q` is a control with no name in the vocabulary a phaser is asked for.

**A separate Phaser front end.** ADR-0053's own logic argues for it — rate, depth, stages and
feedback is a different control surface from rate, depth, voices and spread. Rejected because
it is repackaging rather than rewriting: the blocks are independent and either can be split
out later at the cost of an identity, while five plugins becoming seven now is a cost paid
before anything asks for it.

**Put the first-order allpass in `primitives::filter`.** It is a one-pole filter and sits with
`OnePoleLp` by that reading. Rejected: the property it shares with the Schroeder allpass —
unity magnitude at every frequency — is the one that classifies it, and nothing in `filter`
has it.

## Consequences

**A sixth identity and a sixth set of saved state**, which is the cost ADR-0047 named and
ADR-0053 accepted. Six CLAP IDs and six VST3 class IDs, verified present in both built
bundles rather than assumed.

**Rotary is not reached and is not attempted.** It needs three things none of which exist: a
parallel band split for horn and drum, a rotor coupling amplitude to pitch and pan on one
oscillator, and a rate ramp for spin-up and brake. `Lfo::set_rate` is immediate and nothing
in the crate glides it. That is a separate piece of work (R90).

**The sweep's mix is a crossfade and the cascade's depth is not.** Vibrato is the sweep at
full wet, so that control has to reach a place with no dry in it; a cascade at full wet has no
notches at all, the notches being the interference. Two controls that look alike and are not.

## Evidence

`--bin phaser`, and the figures it prints rather than ones quoted here. It holds the notch
count against the stage count, the comb coherence against `--bin flange`'s, the resonance
against its `1 / (1 - g)` bound, and two comparisons about how the sweep is applied.

**A null result worth recording, because the citation invites the opposite.** The textbook
reason to realise a swept allpass as a lattice is structural losslessness: a moving
coefficient cannot make it gain level, which a direct form does not guarantee. Measured, the
two realisations agree to three digits while the sweep stays under a few hertz. The direct
form is a couple of per cent up by twenty and half again by fifty, and above a few hundred the
lattice is the worse of the two — that regime being ring modulation rather than filtering. So
the lattice is the right choice and the margin is one order of magnitude, not the several the
claim reads like. A core test cannot see the difference at phaser rates, and
`sweeping_the_break_does_not_move_the_level` says so rather than implying it checks the
realisation.

What the same bin shows is worth more: reading the sweep once per segment and **interpolating
the coefficient** rather than holding it cuts the error against a per-sample reference by
fifteen to thirty times at every rate tried. Segmenting at a fixed length rather than at the
host's block boundary is what makes the output independent of block size, which
`the_block_size_the_host_chooses_cannot_be_heard` holds bit-exactly.
