# Claude

# Micropitch

Two voices, each detuned a little, each able to start a little late, and each placed where you want it. A widener first, a doubler at the far end of the delay control, and not a pitch shifter.

## Signal path

```text
 in L ─► line L ─► V1: two reads crossfaded, walking a window (Detune, Offset, drift) ─► × Level ─► Pan ─┐
 in R ─► line R ─► V2: the same, its own Detune and Offset ────────────────────────────► × Level ─► Pan ─┴─(+)─► × Mix ─┐
 in L/R ───────────────────────────────────────────────────────────────────────────────────── × (1 − Mix) ─────────────(+)─► × Out Gain ─► out
```

- **A voice is a read that drifts through a window.** A read pointer moving steadily behind the write is a pitch shift; the second read, half a window behind, takes over as the first wraps, which is the splice a few cents makes rare.
- **Each voice reads its own channel and is then placed**, so a stereo source keeps its sides on the way in and Pan decides where each voice is heard.
- The drift moves each Detune on its own axis, half a cycle apart between the voices.

## Why this is cheap when pitch shifting is not

The artefact that dominates a pitch shifter, the splice back after the read has drifted, is hundreds of times rarer at a few cents and lands under a second read at full gain (`dsp-core/src/effects/README.md`). That is the whole reason the effect is affordable and the reason the detune control stops where it does: past its ceiling the splice stops being rare enough to hide.

`splice_interval_for_cents` is the figure, free of any instance, so the panel can state it without building a detuner to hold it.

## A voice is placed, not a channel

The two are **V1 and V2**, not left and right. Each reads its own input channel, and each has its own **Pan**. They start hard apart, which is the widener this has always been, at the ends of an equal-power law a voice reaches one side at unity and the other not at all, so the default is exactly the fixed left-right pairing it replaces.

Bringing both to the centre is what makes it work in mono: two voices hard apart carry opposite detunes on opposite sides, and summing them lays two pitches on top of each other. Reading each voice from its own channel rather than from a mono sum is deliberate, so a stereo source keeps its channels apart on the way in.

## A voice is a detune and a distance

Each voice carries a **signed** detune and its own **offset**. Signed, because the two are not always a mirror: the widener leans them opposite ways, and a doubler leans both whichever way suits the part. The offset sits *in front of* the detune, the drift being a walk through the window and the offset saying where that window sits.

## Level is per voice, and that is what makes one voice a setting

Turning one voice to zero leaves a single detuned voice against the dry. That is a setting people want, not half of this one, so it is a level per voice rather than a balance between them.

Mix is separate and is the component's own: it blends the detuned pair against the dry, and a second dry/wet over it would be two controls on one path.

## The EVH setting

Sharp on the left, flat on the right, one voice a quarter of a second back and the other half a second. Hard to call anything but a doubler: past a certain distance the ear stops hearing one thicker player and starts hearing two, and the detune is the only thing keeping the two from phasing against each other.

It is the setting that drove the per-voice detune and the long offsets. The fixed left-down pairing could not lean the sharp side left, and a line sized to the window could not reach a quarter of a second.

## What is not here

**Feedback.** The machines this borrows from have it, and a detuner fed back on itself climbs, an arpeggio rather than a widener. A different effect, and a different ticket.

**More than two voices.** Two is what the component is. `VOICES` is named rather than written as a literal in the panel, the presets and the write-out, so the count is one fact when it changes.

## The drift

A detune that sits still is a comb the ear finds and holds on to, which is the whole reason the drift exists (`dsp-core/src/effects/README.md`).

**Depth** is how far each side wanders from where its Detune knob put it, in cents, and **Rate** is how fast. Each side travels in its own direction, so a pair at +8 and −8 with a depth of 1 runs +7..+9 and −7..−9: the pair widens and narrows rather than sliding. A side set to no detune has no direction to lean and stays put. The two sides travel **in opposition**, half a cycle apart, two voices at the same point of the same wobble being one voice twice as loud.

**Shape** runs the drift from a triangle, which passes through every detune between the two ends, to a square, which spends its time at the ends. **Skew** makes the widening and the narrowing take different lengths of time. **Bias** holds each side further out along its own detune, or closer in, without widening the swing, so a pair biased out is a widener that narrows briefly (`bias_holds_the_drift_out_or_in`). **Jitter** is the one that matters most for the illusion: shape and skew change the curve, but the curve still comes round the same every cycle and the ear learns it. Jitter makes the wander arrive late and early and never twice at the same place, which is what a second player does and an oscillator does not. It perturbs the wobble's timing rather than adding one of its own, so at no Depth it does nothing.

Slow is the setting. A wander over several seconds reads as two players; the same depth at a few hertz is vibrato, which is a different effect with a different name. The picture above the knobs is drawn from the same oscillator the audio runs through, so what it shows is what is heard (`dsp-core/src/effects/README.md`).

`Wide Guitar` is the preset this was built for, and carries a cent at 0.18 Hz.
