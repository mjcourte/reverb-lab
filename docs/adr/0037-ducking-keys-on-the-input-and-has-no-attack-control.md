# 0037. Ducking keys on the input and has no attack control

Accepted.

## Context

Dogfooding's complaint was that the larger reverbs take over. The available fix was to
turn the reverb down, which buys the next phrase back by giving up the tail that was the
reason for the setting. R47 left two things open: where the ducker reads its key from, and
what its controls are.

## Decision

**The key is the input.** Keyed on the wet, a ducker follows the tail's own smooth decay
and merely shortens it, which is a decay control written the hard way; keyed on the input,
it opens when the source stops, which is the entire effect. This is not a new judgement —
the gate at `WetOutput` already keys on the dry for the same reason and says so in a
comment — so the ducker follows the precedent rather than setting one.

Reading the input rather than the dry *output* matters at a mix of 100 %, on a send: there
is no dry to be heard there, but there is still a source, and the ducker still works.

**Three controls, and the law makes them describe each other.** Reduction is the number of
decibels the key sits above Threshold, capped at Amount. So the duck reaches its full
depth exactly when the input is Amount above Threshold — a sentence that fits in the hover
text, and one that needs no ratio control to complete it. Amount of zero is off, so there
is no separate bypass.

**There is no attack control.** The point is to clear room at the instant the source
arrives, and a slow attack leaves the wet loudest during precisely the transient that
needed the room: the setting would exist only to switch the effect off during the part
that matters. The detector's attack is instant, as the gate's detector is.

## Consequences

Release is therefore the only time control, and it is the musical one: short and the
reverb blooms between words, long and it stays down across a phrase.

Release has a floor, `MIN_RELEASE_MS`. The detector is a rectified peak follower, so a
release shorter than a cycle of the lowest key content lets the envelope ripple at the
key's own frequency; the gain then follows the waveform rather than the level, which is
distortion rather than ducking.

"No attack control" is a claim about the code that the obvious tests do not check, because
they all let the detector settle before reading it. Giving the detector a 5 ms attack left
every one of them passing. `the_duck_engages_on_the_very_first_sample_of_the_source`
exists for that mutation specifically, and the module header's claim is only true because
of it.

The ducker runs last on the wet, after the post tone, so what steps back is the whole wet
path — delay and reverb together — rather than the reverb alone. That is deliberate: the
complaint is about what the wet does to the next phrase, and a delay repeat crowds a vocal
exactly as a tail does.
