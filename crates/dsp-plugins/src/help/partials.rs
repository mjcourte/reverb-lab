//! What a network makes of the partials it holds: the Lab's Lengthen and its late voices,
//! and the voices' shape, which the Voicing shows too.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Lengthen" => {
            "How many times longer the notes in the tail ring than the rest of it. The \
             network listens to its own tail for what is ringing and lets that decay more \
             slowly; at 1x nothing is changed."
        }
        "Lengthen Feedback" => {
            "How loud the sines fed back into the network are, against the notes in the \
             tail they were read from. Each is fed back in turn, every step quieter than \
             the last, so the chain always dies away. At zero nothing is fed back."
        }
        "Lengthen Interval" => {
            "Where the sines fed back sit against the notes they were read from. Up \
             climbs the tail a step at a time, down sinks it. There is no unison, which \
             would hold a note for ever."
        }
        "Late Voice 1" | "Late Voice 2" | "Late Voice 3" | "Late Voice 4" => {
            "How far from each note the network is fed this voice sounds, in semitones. \
             Zero is the note's own pitch."
        }
        "Late Voice 1 Level" | "Late Voice 2 Level" | "Late Voice 3 Level"
        | "Late Voice 4 Level" => {
            "How loud this voice is against the note it follows. It is played into the \
             network and heard only as reverb, placed by the network; at zero it is off."
        }
        "Voice Shape" | "Late Voice Shape" => {
            "Every voice's waveform: triangle to the left, sine in the middle, square to \
             the right. Band-limited, so a high voice loses its top harmonics rather than \
             folding them back."
        }
        _ => return None,
    })
}
