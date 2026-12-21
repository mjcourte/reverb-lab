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
        "Voice Feedback" => {
            "How loud the sines fed back into the network are, against the notes in the \
             tail they were read from. Each comes back as a note of its own and is fed \
             back in turn, every step quieter than the last by at least this much, so the \
             chain always dies away. At zero nothing is fed back."
        }
        "Voice Interval" => {
            "Where the sines fed back sit against the notes they were read from. Up \
             climbs the tail a step at a time, down sinks it. There is no unison, which \
             would hold a note for ever."
        }
        _ => return None,
    })
}
