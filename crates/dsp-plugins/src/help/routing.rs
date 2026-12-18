//! The feed matrix: what reaches what, and the two mutes.
//!
//! The Lab is the only panel that offers any of it.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Input -> Delay" => {
            "How much of the input reaches the delay. At zero the delay is silent and \
             anything you hear from it is its tail running out."
        }
        "Input -> Reverb" => {
            "How much of the input reaches the reverb directly. Turn this down with the \
             send up and the reverb hears only the delay's repeats, which puts the two \
             in series rather than side by side."
        }
        "In -> Out" => {
            "How much dry signal reaches the output, before Mix blends it against the wet. \
             Two controls over one path: at Mix 100% the dry is gone whatever this says."
        }
        "Delay -> Out" => "How loud the delay is in the output, independent of the reverb.",
        "Delay -> Reverb Send" => {
            "How much of the delay's output is fed into the reverb, so the repeats are \
             themselves reverberated. At zero the two run side by side."
        }
        "Reverb -> Out" => "How loud the reverb is in the output, independent of the delay.",
        "Mute Delay" => {
            "Silences the delay in the output while leaving its level where it was. The \
             send is unaffected, so the reverb carries on being fed by repeats you can \
             no longer hear."
        }
        "Mute Reverb" => {
            "Silences the reverb in the output while leaving its level where it was. The \
             tail carries on decaying underneath, so unmuting rejoins it part-way rather \
             than restarting it."
        }
        _ => return None,
    })
}
