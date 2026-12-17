//! The gate and downward expander, which is `GateGroup` in `params/dynamics.rs`.
//!
//! No panel offers it. The text is here because the group is, and because the hysteresis
//! margin and the range ceiling are the sort of fact that has to be rediscovered
//! otherwise.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Gate" => {
            "Where the gate sits, and the two places are different devices. Wet Output \
             cuts the tail off when the source stops, which is the gated-reverb sound. \
             Into Effects gates what the delay and the network are fed, so quiet playing \
             never earns a tail. The dry signal you hear underneath is untouched either \
             way."
        }
        "Gate Threshold" => {
            "The level the key signal has to reach to open the gate. It closes three \
             decibels lower: without that margin a signal sitting right at the threshold \
             chatters open and shut at the rate of its own ripple."
        }
        "Gate Range" => {
            "How far down closed is. A floor rather than a target, and rarely wanted at \
             its maximum — a tail cut to 40 dB down reads as a gate, while one cut to \
             silence reads as a fault."
        }
        "Gate Ratio" => {
            "How steeply the level falls away below the threshold. At 1:1 the gate is \
             bypassed entirely; by 20:1 it is indistinguishable from a hard gate, and the \
             middle is a downward expander that thins quiet passages rather than removing \
             them."
        }
        "Gate Attack" => {
            "How quickly the gain opens. Fast enough to catch a transient but not \
             instant: a step in gain is a step in the signal, which is a click."
        }
        "Gate Hold" => {
            "The shortest time the gate will stay open once the signal has dropped. The \
             control for material that dips in the middle of a note rather than at the \
             end of one, where hysteresis alone is not enough."
        }
        "Gate Release" => {
            "How quickly the gain closes once the hold has run out. Long release is a \
             tail that fades; short is the abrupt cut-off."
        }
        _ => return None,
    })
}
