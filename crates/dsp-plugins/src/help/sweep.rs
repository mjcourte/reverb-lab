//! The sweep over a delay line's read position, shared by every plugin that has one.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Mod Depth" => {
            "How far the delay times wander. A little stops a clean repeat sounding \
             static; a lot is chorus or vibrato."
        }
        "Mod Rate" => "How fast the delay times wander.",
        "Mod Shape" => "The waveform the delay modulation follows.",
        "Mod Skew" => {
            "How lopsided the sweep is. At zero it is the shape the Shape control names. \
             Turned either way the sweep rises faster than it falls, or the reverse, \
             which is what the analogue choruses worth copying actually do: the circuit \
             charging the sweep is not the circuit discharging it. The ends of the sweep \
             stay where they are, so this can be moved while a note is playing."
        }
        "Mod Bias" => {
            "Shifts the sweep off its resting time, in the same milliseconds the depth is \
             in. The sweep keeps its width and sits somewhere else, which on two lines \
             moves the ratio between them rather than both equally."
        }
        "Mod Jitter" => {
            "How much the sweep wanders off its own period. None is a machine and a little \
             is a mechanism with slack in it; this is what separates a tape from a chorus \
             set to the same depth and rate."
        }
        "Mod Stereo" => {
            "How far apart the two lines read the sweep, in turns. At zero they swing \
             together, which moves the image rather than widening it; at half a turn one \
             rises while the other falls."
        }
        "Mod Stereo Phase" => {
            "How far apart the two sides' modulation sits. At zero both wander together, \
             which is vibrato; wide apart it opens into stereo movement."
        }
        _ => return None,
    })
}
