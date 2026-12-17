//! Hover text for the Tremolo's controls.
//!
//! `Tremolo` and the shape and rate beside it are also `TremGroup` in `params.rs`, which
//! no panel offers; `Trem Phase` is that group's name for `Trem Stereo`.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Tremolo" => {
            "Where the tremolo sits, and as with the gate the two places are different \
             devices. Input puts it in front of everything, so the dry you hear under the \
             effects pulses with them — a tremolo pedal. Into Effects pulses only what \
             the delay and the network are fed, leaving the dry steady underneath. At \
             full wet the two are the same thing."
        }
        "Trem Rate" => "How fast the level pulses.",
        "Trem Sync" => {
            "Take the rate from the host's tempo instead of the Rate knob. The knob then \
             shows the division driving it."
        }
        "Trem Div" => {
            "Which note length one pulse lasts, when Sync is on. A division faster than \
             the Rate knob can reach lands on its top end."
        }
        "Trem Depth" => {
            "How far the level falls at the bottom of each pulse. At full depth it \
             reaches silence, which is a gate with a sine on it rather than a louder \
             tremolo."
        }
        "Trem Shape" => {
            "The waveform the level follows, as an axis rather than a list: triangle at \
             one end, square at the other, sine in the middle. The square is steep rather \
             than instant, because a true one would click."
        }
        "Trem Phase" | "Trem Stereo" => {
            "How far apart the two sides pulse. At zero both duck together, which is a \
             tremolo; half a turn puts them in opposition, which is an auto-pan."
        }
        "Trem Skew" => {
            "How much of the cycle is spent falling rather than rising. Negative falls \
             sharply and recovers slowly, which is what an optical cell does; positive is \
             the other way round. The centre is the shape as it was."
        }
        "Trem Bias" => {
            "Which end of the cycle the level loiters at. Positive sits open and dips; \
             negative sits shut and pulses. It moves the baseline without widening the \
             swing, so the end it leans away from stops quite reaching."
        }
        "Trem Jitter" => {
            "How much of the movement is drift rather than oscillator. A little is a lamp \
             on an unsteady supply; all the way is no cycle left at all."
        }
        "Trem Bands" => {
            "How far apart the low and high halves of the signal pulse. At zero they move \
             together, which is a tremolo; half a turn puts them in opposition, which is \
             a harmonic tremolo — the tone sweeps and the level stays where it is."
        }
        "Trem Split" => {
            "Where the signal divides into the two halves Bands moves against each other. \
             Does nothing while Bands is at zero, because then there is only one half."
        }
        "Trem Medium" => {
            "Which machine the signal is pretending to have come through. Clean is no \
             machine at all. The oscillator is in front of it, so the loud half of each \
             cycle is driven harder than the quiet half."
        }
        "Trem Character" => {
            "How far into the medium the signal is pushed. Nothing to drive on Clean."
        }
        "Trem Mix" => "Dry against the modulated signal for the whole plugin.",
        _ => return None,
    })
}
