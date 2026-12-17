//! What the repeats are pushed through, and which machine it pretends to be.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Delay Character" => {
            "How hard the delay is driven into its soft clipping, bit reduction and rate \
             reduction. What those are is set by Character Device."
        }
        "Character Device" => {
            "Which device Delay Character drives: Analog is a companded bucket brigade \
             that darkens with the delay time, Tape adds magnetic hysteresis and wow, \
             Digital is word length and sample rate, Tube is asymmetric drive that \
             blocks and recovers slowly, Solid State clips harder and recovers at once. \
             Each device only touches the blocks it actually had."
        }
        _ => return None,
    })
}
