//! The ducker, which every plugin with a wet path to hold back composes.
//!
//! One detector, one threshold and one release, read two ways: `Duck` moves the level and
//! `Swell` moves the decay.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Duck" => {
            "How far the wet steps back while the source is playing, so a long tail can \
             stay long without sitting on top of the next phrase. Zero is off, which is \
             why there is no separate switch. The reduction is however many decibels the \
             input is above Threshold, so the duck reaches this depth exactly when the \
             input is this far over it."
        }
        "Swell" => {
            "How much of the decay the source takes away while it plays, so the tail opens \
             out after the note instead of arriving at full length. It shares the \
             detector, Threshold and Release with Duck, because both ask the input the \
             same question — but ducking moves the level and leaves the tail alone, \
             while this moves the tail and leaves the level alone."
        }
        "Duck Thresh" => {
            "The input level at which ducking starts. It keys on the input rather than \
             the tail, so the wet opens again when the source stops instead of merely \
             decaying faster — and it still works on a send, at a mix of 100 %, where \
             there is no dry to be heard."
        }
        "Duck Release" => {
            "How fast the wet comes back once the source stops. The musical control of \
             the three: short and the reverb blooms between words, long and it stays \
             down across a phrase. There is no attack, because the room has to be \
             cleared by the transient that needs it."
        }
        _ => return None,
    })
}
