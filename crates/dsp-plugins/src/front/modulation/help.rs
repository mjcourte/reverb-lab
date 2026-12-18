//! Hover text for the Modulation's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Sweep Sync" => {
            "Take the rate from the host's tempo instead of the Rate knob. The knob then \
             shows the division driving it."
        }
        "Sweep Div" => {
            "Which note length one sweep lasts, when Sync is on. A division faster than \
             the Rate knob can reach lands on its top end."
        }
        "Sweep Rate" => {
            "How fast the sweep runs. Slow is width and movement; fast enough and the \
             sidebands separate and it is heard as vibrato or as a warble rather than \
             as motion."
        }
        "Sweep Shape" => {
            "A continuous axis rather than a menu, with triangle at one end, sine in the \
             middle and square at the other. The places between the three are the point \
             of it: a sweep part-way to square spends longer at each extreme without \
             the jump. Square is a tanh-limited sine, so the edge is steep but finite."
        }
        "Sweep Skew" => {
            "Leans the sweep so the climb and the fall take unequal time, without \
             putting a corner in it. The up-down asymmetry old analogue units have, \
             which is a bigger part of their character than the waveform is."
        }
        "Sweep Bias" => {
            "Shifts where the sweep sits without widening how far it reaches, so a depth \
             chosen to keep the read pointer clear of the floor still clears it. Pushes \
             the time the sweep spends toward one end of its travel rather than the \
             other."
        }
        "Sweep Jitter" => {
            "Mixes filtered noise into the sweep. A blend rather than an addition, so it \
             takes the oscillator's place rather than widening the excursion: at full it \
             is the oscillator gone and the delay wandering on its own."
        }
        "Sweep Feedback" => {
            "Returns the swept output to its own input, which is what turns a chorus \
             into a flanger: the comb's peaks stop being gentle and start to ring. One \
             loop, fed by one read, which sweeps at the deepest heard voice's depth. Stops \
             short of unity because the loop has to stay stable."
        }
        "Sweep Flavour" => {
            "Which kind of machine the sweep pretends to be, and it decides more than \
             the tone. BBD means a bucket brigade, and a bucket brigade has a clock \
             rather than a read pointer, so its sweep reaches further out than in. That \
             asymmetry is part of what a bucket brigade is, which is why it is not a \
             separate control. Clean is no machine at all. The colour lands on what you \
             hear and not only on the repeats, so it is audible with the feedback at \
             zero, which is where a chorus lives."
        }
        "Sweep Character" => {
            "How much of the flavour is applied. Nothing at zero, and nothing at any \
             setting when the flavour is Clean, which is why it greys out there."
        }
        "Dry Level" => {
            "The untouched signal, as a channel of its own rather than one end of a \
             crossfade. That is what lets the dry and the voices be placed \
             independently. At zero there is nothing left for the voices to beat \
             against, which is vibrato; against one voice at about the same level the \
             comb is deepest, which is what a flanger wants."
        }
        "Dry Balance" => {
            "Where the dry sits. A balance and not a pan: the dry may be a stereo source \
             and summing it in order to place it would throw away the image the voices \
             are there to widen. The voices sum their input because each is one read of \
             one line and has nowhere else to come from."
        }
        "Voice 1 Level" | "Voice 2 Level" | "Voice 3 Level" | "Voice 4 Level" => {
            "How loud this voice is, and whether it is here at all: zero is off. There \
             is no count to set, because a level of zero already says it."
        }
        "Voice 1 Pan" | "Voice 2 Pan" | "Voice 3 Pan" | "Voice 4 Pan" => {
            "Where this voice sits. Every voice goes where its own pan puts it on both \
             channels, which is what lets a mono source hear voices spread across the \
             field — and why the input is summed on the way into them."
        }
        "Voice 1 Depth" | "Voice 2 Depth" | "Voice 3 Depth" | "Voice 4 Depth" => {
            "How far this voice sweeps, as a share of Delay Time rather than a figure in \
             milliseconds. That is deliberate: a sweep deeper than the time it is \
             centred on would ask for a read position that does not exist, and a share \
             cannot. Depth per voice and not level: the units these come from gave each \
             voice its own excursion and never a mixer for them, and voices at unequal \
             depths is what keeps three of them from sounding like one loud one."
        }
        "Voice 1 Phase" | "Voice 2 Phase" | "Voice 3 Phase" | "Voice 4 Phase" => {
            "Where in the cycle this voice starts. Two voices half a turn apart are in \
             full opposition, which is where a stereo chorus gets its width: the voices \
             disagree about when, and the ear reads that as space. Three a third of a \
             turn apart is a tri-chorus."
        }
        "Wet Low Cut" => {
            "A high-pass on the voices alone, before the dry is added. The control a \
             chorus on a bass wants: dry and swept copy beat hardest at the bottom, \
             where the ear reads the beating as the level moving rather than as the \
             pitch. Off at its lowest setting."
        }
        "Wet High Cut" => {
            "A low-pass on the voices alone. Distinct from what Flavour does, which \
             darkens by modelling a medium: this darkens uniformly. On the wet rather \
             than the output, so it shapes the effect and leaves the dry as it arrived. \
             Off at its highest setting."
        }
        _ => return None,
    })
}
