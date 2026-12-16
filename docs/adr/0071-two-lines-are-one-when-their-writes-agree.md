# 0071 — Two lines are one when their writes agree, not only when their settings do

## Status

Accepted. Strengthens the rule `every_preset_actually_uses_both_lines` was written for.

## Context

The Dual Delay feeds **both** lines the same signal unless the source is genuinely stereo.
`Ping Pong` shipped centred because of that and was caught by ear; the guard written
afterwards compares the four pairs a preset can differ in — times, offsets, feedbacks,
cross-feeds — and calls a preset dual if any differ.

`One Way Cross` differed in its cross-feeds, 0.0 and 1.0, and was still mono. It was found
by ear, from a test bundle, exactly as `Ping Pong` had been.

The arithmetic says why. With `direct = 1 - crossfeed`, the two writes are

```text
  L = in + f_L (1 - c_l) + f_R c_l
  R = in + f_R (1 - c_r) + f_L c_r
```

whose coefficient vectors on `(f_L, f_R)` are `(1 - c_l, c_l)` and `(c_r, 1 - c_r)`. They
are equal when

```text
  c_l + c_r == 1
```

and then, at equal times and equal feedback with a mono source, the two lines hold the same
samples for ever. `c_l = 0, c_r = 1` is the extreme case of that condition, not an escape
from it — which is the opposite of what the preset's name suggests, and why a guard reading
parameters could not see it. The symmetric case the old rule did describe, `c_l == c_r`, is
a different route to the same place: identical lines stay identical under a symmetric write.

## Decision

The guard renders. `every_preset_measures_different_on_the_two_sides` plays an impulse
through each preset from a **mono** source and requires the two outputs to differ by more
than 1e-3 somewhere. The parameter check stays, because it names which pair to reach for;
this one is what decides.

`One Way Cross` gets two times — 360 and 540 ms. The lines still hold identical samples,
since `c_l + c_r == 1` is what the preset is *for*; a different read is the only thing that
can part them, and it does.

## Consequences

The rule to state is about writes rather than settings: two lines are one whenever their
write coefficients agree, and a preset that differs in its parameters can still be mono.

Found by ear twice now, by a test never. The lesson is narrow: a guard over a plugin's
parameters is a guard over what someone thought the parameters meant. The thing that is
heard is samples, and samples are cheap to render in a test.
