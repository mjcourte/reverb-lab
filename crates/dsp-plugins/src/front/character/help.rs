//! Hover text for the Character's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Character Mode" => {
            "Which machine the signal passes through. Tape adds magnetic hysteresis, \
             Dig is word length and sample rate, Tube is asymmetric drive that blocks and \
             recovers slowly, Solid clips harder and recovers at once, and BBD is the \
             compander and drive of a bucket brigade without the line it would sit in. \
             Clean is no machine at all."
        }
        "Character Amount" => {
            "How far into the machine the signal is pushed. Every mode is a wire at zero. \
             A quiet signal passes nearly untouched at any setting, because each stage \
             leaves small signals alone and bites as the level rises."
        }
        "Character Mix" => "Dry against the machine, for the whole plugin.",
        _ => return None,
    })
}
