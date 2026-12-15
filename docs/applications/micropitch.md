# Claude

# Micropitch

Two voices, each detuned a little, each able to start a little late, and each placed
where you want it. A widener first, a doubler at the far end of the delay control, and
not a pitch shifter.

## Why this is cheap when pitch shifting is not

Reading a delay line faster or slower than it is written makes the read drift, so it has
to be spliced back, and the splice is a discontinuity. How often it comes round is

```text
  interval = window / |ratio - 1|
```

A few cents is a ratio a hair off unity, so the splice is hundreds of times rarer than an
octave's. It also lands under a second read half a window away that is at full gain at
that moment. The artefact that dominates a pitch shifter is here a rare event with
something over it — which is the whole reason the effect is affordable, and the reason
the detune control stops where it does. Past its ceiling the splice stops being rare
enough to hide.

`splice_interval_for_cents` is the figure, free of any instance, and the sample rate
cancels out of it.

## A voice is placed, not a channel

The two are **V1 and V2**, not left and right. Each reads its own input channel, and each
has its own **Pan**. They start hard apart, which is the widener this has always been —
at the ends of an equal-power law a voice reaches one side at unity and the other not at
all, so the default is exactly the fixed left-right pairing it replaces.

Bringing both to the centre is what makes it work in mono. Two voices hard apart carry
opposite detunes on opposite sides, and summing them lays two different pitches on top of
each other; two in the middle are a detune that folds down intact. Reading each voice from
its own channel rather than from a mono sum is deliberate: with a mono source the two
lines hold the same signal anyway, and with a stereo source the channels are still kept
apart on the way in.

## A voice is a detune and a distance

Each voice carries a **signed** detune and its own **offset**. Signed, because the two are
not always a mirror: the widener leans them opposite ways, and a doubler leans both
whichever way suits the part. The offset sits *in front of* the detune — the drift is a
walk through the window, and the offset only says where that window sits.

The component used to pair a lowering left with a raising right and had no offset at all,
sized to its window. Both of those were in the way of one setting, which is now a preset
(see below), and generalising them cost one float per side.

## Level is per voice, and that is what makes one voice a setting

Turning one voice to zero leaves a single detuned voice against the dry. That is a
setting people want, not half of this one, so it is a level per voice rather than a
balance between them.

Mix is separate and is the component's own: it blends the detuned pair against the dry,
and a second dry/wet over it would be two controls on one path.

## The EVH setting

Sharp on the left, flat on the right, one voice a quarter of a second back and the other
half a second. Hard to call anything but a doubler: past a certain distance the ear stops
hearing one thicker player and starts hearing two, and the detune is the only thing
keeping the two from phasing against each other.

It is the setting that drove the per-voice detune and the long offsets. The fixed
left-down pairing could not lean the sharp side left, and a line sized to the window could
not reach a quarter of a second.

## What is not here

**Feedback.** The machines this borrows from have it, and a detuner fed back on itself
climbs — an arpeggio rather than a widener. A different effect, and a different ticket.

**More than two voices.** Two is what the component is. `VOICES` is named rather than
written as a literal in the panel, the presets and the write-out, so the count is one fact
when it changes.
