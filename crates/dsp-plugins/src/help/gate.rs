//! The gate and downward expander, which is `GateGroup` in `params/dynamics.rs`.
//!
//! Two panels draw it, which is why the text is here rather than in either. The hysteresis
//! margin, the range ceiling and Ratio being the switch are the sort of fact that has to be
//! rediscovered otherwise.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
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
            "How steeply the level falls away below the threshold, and the gate's only \
             switch. At 1:1 it is bypassed entirely; by 20:1 it is indistinguishable from \
             a hard gate, and the middle is a downward expander that thins a quiet tail \
             rather than removing it. It sits across the wet output, keyed on the dry, so \
             what you hear underneath is untouched."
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
