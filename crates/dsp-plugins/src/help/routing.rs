//! The feed matrix: what reaches what, and the two mutes.
//!
//! Named by stage as the parameters are, where the Lab's grid says Early and Late: a host's
//! list has no grid beside it to say which delay. The Lab is the only panel that offers any
//! of it.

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
        "Input -> Pitch" => {
            "How much of the input reaches the pitch voices. They run first, so what they \
             make can go on to every stage after them."
        }
        "Pitch -> Delay" => {
            "How much of the detuned voices the delay is fed, so the repeats carry them. \
             Added to what the input sends it."
        }
        "Pitch -> Reverb" => {
            "How much of the detuned voices the reverb is fed. A tail fed this and no dry \
             is a widened copy of the note, with the note itself left clean."
        }
        "Pitch -> Tremolo" => "How much of the detuned voices the tremolo is fed.",
        "Pitch -> Out" => {
            "How loud the detuned voices are in the output on their own. At zero they are \
             heard only through whatever else they feed."
        }
        "Input -> Tremolo" => {
            "How much of the input reaches the tremolo, which runs last. The dry still \
             reaches the output as well unless Mix or the dry level says otherwise."
        }
        "Delay -> Tremolo" => {
            "How much of the delay is fed to the tremolo, so the repeats pulse. Turn down \
             the delay's own level and they are heard only through it."
        }
        "Reverb -> Tremolo" => {
            "How much of the reverb is fed to the tremolo, so the tail pulses. Turn down \
             the reverb's own level and it is heard only through it."
        }
        "Tremolo -> Out" => {
            "How loud the tremolo is in the output. Nothing it is fed is heard until this \
             is up."
        }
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
