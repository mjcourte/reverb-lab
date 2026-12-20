//! Hover text for the Flutter's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Threshold" => "Where compression starts. Everything the flutter does happens above this.",
        "Ratio" => "How hard it pulls back above the threshold. 1 is off; by 20 it is a limiter.",
        "Knee" => "How gradually the ratio arrives, spread either side of the threshold.",
        "Attack" => "How fast it clamps down on something that crosses the threshold.",
        "Release" => "How fast it lets go again. This is the time Release Flutter walks.",
        "Makeup" => "Level put back after the compression, before the mix.",
        "Flutter Sweep" => {
            "How far the oscillator walks the threshold, which is what makes the tremolo. \
             It only moves what the compressor is already moving, so quiet passages stay still."
        }
        "Release Flutter" => {
            "How far the oscillator walks the release time. Measures as almost nothing: \
             release sets how fast the gain recovers, not where to. Reach for Sweep instead."
        }
        "Flutter Rate" => "How fast the oscillator runs, for both destinations.",
        "Flutter Shape" => {
            "Triangle through sine to square, as one axis with the sine in the middle."
        }
        "Flutter Skew" => "Leans the waveform, so the rise and the fall take different times.",
        "Flutter Bias" => "Pushes the sweep off centre, toward one end of its travel.",
        "Flutter Jitter" => {
            "Randomises each cycle, so the flutter stops being something you can tap along to."
        }
        _ => return None,
    })
}
