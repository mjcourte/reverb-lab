//! Hover text for the Ring's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Ring Carrier" => {
            "How fast the carrier runs, from a slow sway at the bottom to a clangorous \
             hard tone at the top. It is the control that decides which of the three \
             effects this is: below hearing the gain is heard as the level moving, and \
             above it the two sidebands part company with the source and are heard as \
             notes of their own. The readout under Depth names where you are."
        }
        "Ring Sync" => {
            "Takes the carrier from the host's tempo instead of the knob. The fastest \
             division a host offers is near the bottom of the carrier's range, so this \
             reaches the slow, rhythmic end and not the clangorous one — which is the \
             end that wants to be in time anyway."
        }
        "Ring Div" => {
            "Which division the carrier runs at while Sync is on. The knob is put away \
             while it is, because the two would otherwise be two answers to one question."
        }
        "Ring Depth" => {
            "Where the carrier sits against the dry signal, which is the whole axis this \
             plugin is built on. At zero it is a wire. Below halfway the carrier never \
             reaches zero, so the gain is an envelope and the source is still in the \
             output with sidebands around it. At halfway it just touches zero, and past \
             that it crosses — the signal turns over for part of every cycle and the \
             source itself drops out, until at full there is none of it left and only \
             the sum and difference remain. There is no Mix knob because this is it: \
             blending the dry back in is the same arithmetic as turning this down."
        }
        "Ring Stereo" => {
            "How far the right channel's carrier lags the left. At audio rate this reads \
             as width rather than as movement across the field: the two sides get the \
             same sidebands with different phases, which is what pulls them apart. At \
             the top of the range the two carriers are in opposition and a mono sum \
             cancels the effect outright, so check a wide setting in mono before \
             committing to it."
        }
        "Ring Shape" => {
            "The carrier's waveform, from triangle through sine to square. A sine puts \
             energy at the sum and the difference and nowhere else, which is two new \
             partials for every one that went in; anything else gives the carrier \
             harmonics of its own and each of those brings a pair with it, so the result \
             is a cluster. It is also the control that decides whether the top of the \
             carrier's range folds, and a sine never does."
        }
        "Ring Skew" => {
            "How far the carrier's rise and fall are from equal. At zero they match. \
             Away from it the cycle leans, which puts energy into even harmonics of the \
             carrier and so into a second family of sidebands between the first."
        }
        "Ring Bias" => {
            "Which end of its cycle the carrier loiters at, with both of its peaks pinned \
             where they were. Not another Depth: Depth decides how much of the source \
             survives, and this leaves that alone and changes the balance between the \
             sidebands instead."
        }
        "Ring Jitter" => {
            "How unsteady the carrier is. The wander is far slower than the carrier runs \
             whatever it is set to, so this is not a detune — it is an oscillator whose \
             amplitude collapses and recovers at random, which is a supply that cannot \
             hold it."
        }
        _ => return None,
    })
}
