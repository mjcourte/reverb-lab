//! The feedback delay network: its size, its decay, its colour and the three things that
//! modulate it.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Density" => {
            "One control from a single clean delay to a diffuse cloud, moving line count, \
             scattering, diffusion, stereo spread and modulation together. The ends are \
             meant to be different things, not more or less of one thing."
        }
        "Lines (Max)" => {
            "A CPU ceiling, not a sound control: Density still makes its whole journey \
             within whatever ceiling is set here."
        }
        "Mix Topology" => {
            "How the lines feed each other. Scatter sends every line to every other; \
             Rings pass signal around closed groups, which is what Input Focus turns \
             into a circulating delay."
        }
        "Input Focus" => {
            "Where the input enters the network: at zero it is spread over every line, at \
             full it enters one line per ring. Pairs with Mix Topology — on a ring, turn \
             it up for a circulating delay whose taps land at the cumulative line delays."
        }
        "Ring Amount" => {
            "How many groups the lines are divided into under the Rings topology. Reduced \
             silently to a count that divides the line count evenly."
        }
        "Ring Separation" => {
            "How far apart the rings' delay times sit, so the groups are heard as \
             distinct spaces rather than one."
        }
        "Decay (T60)" => {
            "How long the tail takes to fall by 60 dB. Held roughly constant as Size \
             changes, so the two can be set independently."
        }
        "Size" => {
            "How far apart the delay lines are, which is the space's dimensions. Decay is \
             compensated as this moves, so a bigger room does not also become a longer one."
        }
        "Tone" => {
            "One control from dark to bright, moving the in-loop damping and the bass \
             multiply together. Kept clear of the band where damping provokes throb."
        }
        "Pre-delay" => {
            "Silence between the dry sound and the start of the tail. Reads as distance \
             from the wall rather than as a delay."
        }
        "Low Decay" => {
            "How long the bottom of the tail rings, against what Tone gives it. Under 100 % \
             the lows clear first, which keeps a long tail out of the way of what comes next."
        }
        "High Decay" => {
            "How long the top of the tail rings, against what Tone gives it. Lower is darker \
             the longer it lasts, and the tail's level starts to throb. For dark without the \
             throb, use the low-pass."
        }
        "Width" => {
            "How far apart the two output channels are placed. Past 100 % the tail reaches \
             outside the speakers and loses a little level in mono."
        }
        "Freeze" => {
            "Holds the tail indefinitely and stops new input entering it. Safe to leave \
             on because the mixing matrix is orthogonal, so the held energy neither grows \
             nor dies."
        }
        "Reverb Mod Depth" => {
            "How far the reverb's delay lines wander. The cure for a tail that is \
             spectrally smooth but still heard as ringing."
        }
        "Reverb Mod Rate" => "How fast the reverb's delay lines wander.",
        "Reverb Mod Shape" => {
            "The waveform of the reverb's own sweep, from triangle through sine in the \
             middle to square. Safe at any setting: this moves read positions and never \
             the mixing matrix."
        }
        "Reverb Mod Skew" => {
            "Makes the reverb's sweep rise and fall at different rates, which no entry in \
             a waveform table does."
        }
        "Reverb Mod Bias" => {
            "Pushes the reverb's sweep to one side of its travel, so the lines spend more \
             of each cycle long than short, or the other way about."
        }
        "Reverb Mod Jitter" => {
            "Wanders the rate of the reverb's sweep. Enough of it turns a periodic \
             wobble into a drift with no beat to lock onto."
        }
        "Matrix Mod Depth" => {
            "Rotates the mixing matrix itself rather than the delay lengths, so the lines \
             exchange energy in a slowly changing pattern. The matrix stays orthogonal \
             throughout, which is what keeps this safe at any depth."
        }
        "Matrix Mod Rate" => "How fast the mixing matrix rotates.",
        "Spread Mod Depth" => {
            "Sweeps where the input enters the network, from spread over every line \
             toward one line per ring and back. Held still, that setting is close to a \
             level trade; swept, it is movement the static control never reaches."
        }
        "Spread Mod Rate" => "How fast the injection point sweeps.",
        "Matrix Mod Shape" => {
            "The waveform the matrix rotates with, from triangle through sine in the middle \
             to square. Safe at any setting: the matrix stays orthogonal wherever the \
             sweep puts it."
        }
        "Matrix Mod Skew" => "Makes the matrix rotate one way faster than it comes back.",
        "Matrix Mod Bias" => {
            "Holds the matrix toward one end of its rotation, so the lines spend more of \
             each cycle mixing one way than the other."
        }
        "Matrix Mod Jitter" => {
            "Wanders the matrix's rotation, so the pattern of exchange never repeats."
        }
        "Spread Mod Shape" => "The waveform the injection point sweeps with.",
        "Spread Mod Skew" => {
            "Makes the injection point gather toward one line per ring faster than it \
             spreads back out."
        }
        "Spread Mod Bias" => {
            "Holds the injection point toward spread or toward focused, so the input \
             spends more of each cycle at one end."
        }
        "Spread Mod Jitter" => {
            "Wanders the injection sweep, so where the input enters never repeats."
        }
        _ => return None,
    })
}
