//! Hover text for the Cascade's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Damping" => {
            "Where the network starts losing its top faster than its middle, so a lower \
             setting is a darker tail."
        }
        "Length" => {
            "How many times longer the notes in the tail ring than the rest of it. The \
             network listens to its own tail for what is ringing and lets that decay more \
             slowly; at 1x nothing is changed."
        }
        _ => return None,
    })
}
