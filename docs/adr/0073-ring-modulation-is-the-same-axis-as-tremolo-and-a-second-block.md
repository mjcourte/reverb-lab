# ADR-0073: Ring modulation is one control with tremolo, and a second block all the same

## Status

Accepted.

## Context

Tremolo, amplitude modulation and ring modulation are the same arithmetic — the signal
times a carrier — at three carrier offsets. ADR-0029 says a mode needs a structural
obstruction rather than convenience, and the design stance says one structure where one
structure will do. So the first question was whether a ring modulator is a setting of
`Tremolo` rather than a block of its own, and if it is not, exactly what stops it.

Two things had to be decided and they pull in opposite directions. The **control** really
is one axis: there is nothing discrete about a carrier's offset, and three plugins for
three positions on it would be the mode switch ADR-0029 exists to refuse. The
**implementation** is where the obstruction turned up.

## Decision

**One control surface, three regions.** Depth is the offset, and both boundaries fall out
of the gain law rather than being chosen:

```text
    g = (1 - depth) + depth * c,        c in -1 ..= 1
```

Its mean over a cycle is `1 - depth`, which is the share of the input that survives, so the
input tone is gone at `depth = 1` and that is ring modulation. Its minimum is `1 - 2 depth`,
which changes sign at `depth = 1/2`, so below a half the gain is an envelope and above it the
signal inverts for part of every cycle. The first boundary of the three is a *rate* and not
a depth — an envelope below the bottom of hearing is heard as the level moving and the same
envelope above it is heard as partials — so the names are volumes in the `(rate, depth)`
plane, the way the network's rooms are volumes in its own space, and `effects::ringmod::region`
is where a setting is asked which one it stands in.

**And a second block, because the carrier has to be read once a sample.** Three things
stopped this being a wider range on `Tremolo`, in increasing order of how hard they are to
work around:

1. `Tremolo` reads its oscillator four times a block and interpolates between the readings.
   That is right for a cycle hundreds of blocks long and its header says why — a gain
   stepping at the block edge is the click R19 cost three commits — and it is nonsense for a
   cycle shorter than one block. A carrier read per block is not a slower carrier, it is the
   block length aliasing the carrier down to something nobody set.
2. A rate threshold choosing between the two paths inside one block would be a mode with no
   switch on the panel, and the gain law would step where the paths met.
3. **`Tremolo::set_depth` is a shipped parameter with a promise attached**: the gain lies
   inside `1 - depth ..= 1` and never exceeds unity, which the Tremolo's panel, presets and
   tests all rest on. A carrier through zero exists to break that promise, and the depth
   that first reaches silence there is a half of this one's. Widening it would re-map a
   control that saved projects already hold.

So the axis is continuous and the panel is one knob, and there are two blocks over one
`Lfo` behind it. The duplication is the carrier's offset arithmetic, which is one line.

**Nothing band-limits the product, and that is measured rather than assumed.** A sine
carrier cannot fold at any setting offered: the highest partial it can make is the carrier's
ceiling above the input, and that does not reach Nyquist at 48 kHz. Every other point on the
shape axis gives the carrier harmonics of its own, and those do fold — at the square end with
a carrier near its ceiling the folded energy reaches about 22 dB below the input tone, which
is plainly audible. That is left in rather than oversampled away, on three grounds: the sine
end is provably clean, the folding is the carrier's harmonics and not the product, and the
player hears the result of a knob they are holding. `--bin sidebands` carries the figures and
the threshold they are read against is labelled as a judgement. **This is the part of the
record most likely to be superseded**: if oversampling is added it should be for the shape
axis at a high carrier and nothing else, and the figures to beat are in that bin.

## Alternatives

* **Widen `Tremolo`'s rate range and its depth law.** Rejected on item 3 above: it re-maps a
  parameter projects already store. Items 1 and 2 would also have to be solved, and the cost
  of the per-sample path — six times the sine carrier's at the square end, in that bin's last
  table — would land on every tremolo whether it wanted it or not.
* **A mode switch between tremolo, AM and ring.** Rejected by ADR-0029. There is no
  obstruction: the offset interpolates, the boundaries are arithmetic, and a switch would
  tear the parameter space at two places that automate perfectly well.
* **A separate Mix control.** Rejected because it is Depth again. Blending the dry against
  the wet at `m` gives `(1 - m depth) + m depth * c`, the same law at depth `m * depth`, so a
  Mix knob would be a second name for one control and a patch reachable two ways.
  `a_blend_against_the_dry_is_this_control_again` is the arithmetic made checkable and
  `the_panel_offers_no_blend_because_depth_is_the_blend` is what stops the knob reappearing.
* **Oversampling the product.** Deferred rather than rejected, with figures, above.

## Consequences

* Two amplitude modulators exist where the stance prefers one. What is shared is the
  oscillator and what is duplicated is the offset, so a change to the carrier's shape, skew,
  bias or jitter still lands in one place.
* Tempo sync reaches one of the three regions. The fastest division a host offers is near the
  bottom of hearing, so a synced carrier is a tremolo in time with the track and cannot be
  the clangorous end. That is stated on the panel's Sync hover text and held by
  `a_synced_carrier_cannot_reach_the_clangorous_end`.
* The shape axis is a timbre control at audio rate and an aliasing control at the same time.
  A player reaching for a hard carrier high up is choosing both, and nothing on the panel
  separates them.
* Half a turn of carrier phase cancels on a mono sum, exactly, because the two sides' gains
  are reflections of each other about the dry. The range reaches it deliberately;
  `half_a_turn_of_carrier_phase_cancels_in_mono` is where the cost is written down.

## Evidence

`cargo run --release -p dsp-measure --bin sidebands` — the sidebands against what
multiplication predicts, the three regions measuring apart, the fold against an oversampled
render of the same settings, and the carrier's cost per sample. `effects::ringmod`'s own
tests hold the two boundaries to the expression they come from.
