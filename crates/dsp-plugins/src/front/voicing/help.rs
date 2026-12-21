//! Hover text for the Voicing's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Interval 1" | "Interval 2" | "Interval 3" | "Interval 4" => {
            "How far from each partial this row sounds, in semitones. Zero is the \
             partial's own pitch."
        }
        "Interval 1 Level" | "Interval 2 Level" | "Interval 3 Level" | "Interval 4 Level" => {
            "How loud this row is against the partial it follows. At 100 % a sine \
             matches the partial's own level; at zero the row is off."
        }
        "Interval 1 Pan" | "Interval 2 Pan" | "Interval 3 Pan" | "Interval 4 Pan" => {
            "Where this row sits. With Input on Mono each voice starts from the centre, so \
             the ends are hard left and hard right; on Stereo each starts from where its own \
             partial sits in the input, and the pan moves it from there."
        }
        "Source" => {
            "The input, which the voices are added to. At zero only the voices are \
             heard."
        }
        _ => return None,
    })
}
