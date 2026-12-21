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
        "Source" => {
            "The input, which the voices are added to. At zero only the voices are \
             heard."
        }
        _ => return None,
    })
}
