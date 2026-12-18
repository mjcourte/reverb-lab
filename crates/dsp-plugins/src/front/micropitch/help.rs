//! Hover text for the Micropitch's controls.
//!
//! `Micropitch` is `MicropitchGroup`'s single cents knob, which no panel offers; this
//! plugin states a cents figure per voice instead.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Micropitch" => {
            "How far the two detuned taps sit either side of the original, in cents. The \
             pair are reciprocals rather than mirrors, so up and down are the same \
             musical distance. Does nothing while Micropitch Mix is at zero."
        }
        "Micropitch Mix" => {
            "How much of the detuned pair is heard. At zero the block is bypassed and \
             Micropitch has no effect at all."
        }
        "Detune Depth" => {
            "How far the detune wanders either side of where the Detune knobs set it. A \
             fixed detune makes a fixed comb against the dry and the ear finds it and \
             holds on; a cent or so of drift keeps the nulls moving. The two sides travel \
             in opposition, each in its own direction, so a pair at +8 and -8 runs +7..+9 \
             and -7..-9 and is never one voice twice."
        }
        "Detune Rate" => {
            "How fast the drift travels. Slow is the setting: a wander over several \
             seconds reads as two players, and the same depth at a few hertz is vibrato, \
             which is a different effect."
        }
        "Detune Shape" => {
            "The drift's waveform, from triangle at zero to square at one. A triangle \
             passes through every detune between the two ends; a square spends its time \
             at the ends and steps between them."
        }
        "Detune Jitter" => {
            "How unsteady the drift is. At zero it is a clean cycle, which is still a \
             pattern the ear can learn; turning it up makes the wander arrive late and \
             early and never twice at the same place, which is what a second player does \
             and an oscillator does not."
        }
        "Detune Skew" => {
            "How far the drift's rise and fall are from equal. At zero it takes as long \
             to widen as to narrow; away from zero one of the two is quick and the other \
             is the rest of the cycle."
        }
        "Detune Bias" => {
            "Which end of the drift the voices loiter at. Positive holds each voice further \
             out along its own detune and brings it back briefly; negative holds it closer \
             in. It moves where the voices rest without widening the swing."
        }
        "V1 Cents" | "V2 Cents" => {
            "How far this side is detuned, and which way: up above zero and down below. \
             Opposite signs make a widener; the same sign on both sides moves the whole \
             part. Small is width without an audible pitch change, and past a few tens \
             of cents it stops reading as space and starts reading as out of tune."
        }
        "V1 Delay" | "V2 Delay" => {
            "How far behind this side starts, before its detune. A few milliseconds is a \
             delay's flavour and pushes the two sides apart; a few hundred is a second \
             take rather than a thicker one, and the detune is what keeps the two from \
             phasing against each other."
        }
        "V1 Level" | "V2 Level" => {
            "How much of this voice reaches the Mix. Separate from Mix itself, which is \
             the blend both voices share: turning one of these to zero leaves a single \
             detuned voice against the dry signal, which is a setting in its own right."
        }
        "V1 Pan" | "V2 Pan" => {
            "Where this voice sits, from hard left to hard right. The two start hard \
             apart, which is the widener; bringing both to the centre is a detune that \
             is still a detune after the sides are summed, for a mono part."
        }
        _ => return None,
    })
}
