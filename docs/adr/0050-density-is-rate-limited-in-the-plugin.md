# 0050. Density is rate-limited, on the plugin's side of the spine, by rate and not by time

Accepted. Completes R19, alongside ADR-0049.

## Context

With ADR-0049's two quantisations gone, what remains of the density macro's zippering is
ordinary per-block parameter motion: the step height scales with how far the control moves
in a block. That is the kind a smoother fixes, and R19 asked for one.

A sweep turns out to be the wrong case to size it against. The tall steps come from a
*jump* — a knob release, a typed value, a preset recall — where the control moves a
tenth of its axis or more between one block and the next. Unsmoothed, four jumps inside
one line-count band measure 99 % to 285 % of output RMS at the boundary they land on.

## Decision

`ReverbLab` carries the density the engine currently has and moves it towards the
parameter by at most `DENSITY_SLEW_PER_SEC` — one full axis a second — each block.
`reset` discards it so the next block takes the parameter whole.

It lives in `reverb-plugin`, not in `reverb-core`. `DensitySpine` is a pure function of
one number and has to stay one: a smoother inside it would make what a preset *means*
depend on what was playing before it, and `--bin presets` could no longer play a preset by
resolving its `Settings` (ADR-0045). R19 said this too, for the same reason.

## Alternatives

**`SmoothingStyle::Linear(ms)` on the parameter**, which nice-plug already offers and which
`next_step(block_len)` would read at block rate for a structural control. Rejected on
measurement. A fixed time makes the per-block step proportional to the jump, so the
guarantee weakens exactly where the problem is worst: `Linear(200 ms)` measures 1.67 % on a
0.02 nudge and 20.52 % on a 0.35 jump, against 8.95 % and 15.77 % for one axis a second;
`Linear(50 ms)` runs from 5.48 % to 65.05 % across the same four. Fixed time is better than
a rate limit on the smallest moves and worse on everything larger, and it spends its whole
time on every move however small, where a rate limit lets a nudge arrive in 19 ms. Both
laws are rows in `--bin zipper`, so the rejected one is measured rather than asserted.

**Per-sample smoothing.** Not available: the spine resolves six structural settings, two of
which reallocate nothing but do rebuild per-line timing and the decay calibration. That is
block work by construction, which is what the `GAIN_SMOOTH_MS` note has always said.

**A slower limit.** Half an axis a second measures better — 5.52 % to 6.62 % across the same
jumps — and takes 699 ms to cross a third of the axis. One a second was taken as the point
where a nudge still reads as immediate.

## Consequences

Worst boundary falls between six- and thirtyfold on a jump, and a nudge of 0.02 arrives in
19 ms, the whole axis in a second. A preset recall that moves density far now glides rather than
cuts; for this control that reads as a morph, and it is the same choice the mute and solo
ramps already make.

The editor's knob shows the parameter, not the limited value, so during a long glide the
panel is ahead of the sound. That is deliberate — the knob is where the control *is* — but
it means the two genuinely disagree for up to a second.

A jump across a line-count boundary is unaffected, because the count change restarts lines
from zero state and the network needs most of a T60 to re-settle. The limiter changes when
that happens and not how loud it is. That is R80, and it is why the jumps this was sized
against all sit inside one band: measured across a boundary, the figures are the line
count's and not the limiter's, and they move non-monotonically with the limit, which is how
the first attempt at this measurement gave 821 % for the *fastest* smoothing.

## Evidence

`--bin zipper`'s jump section, which sweeps the candidate limits over four jumps and counts
every boundary in the second after each, so a limiter's own ramp is charged to it rather
than hidden past the end of the window. In `reverb-plugin`,
`density_never_moves_faster_than_its_limit_however_far_it_is_asked_to` holds the guarantee,
and `density_takes_the_first_block_whole_and_glides_after_it` and
`density_takes_a_block_whole_again_after_a_reset` hold the snap. Mutation-tested: passing
the target through unlimited fails all three, and gliding from zero on the first block
fails two.
