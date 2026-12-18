//! The delay line: where it reads, how much comes back, and what the loop does to it.
//!
//! The `L`/`R` entries are the two-line plugins' and the bare ones are the single-line
//! plugins'; both are the same control, so neither is explained twice.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Delay Time" => {
            "How far back the line is read, with any sweep at rest. This is the control that \
             decides which effect you are hearing: a millisecond or two combs and flanges, \
             ten to twenty-five is a chorus, and past that it stops fusing and becomes a \
             doubler or an echo."
        }
        "Delay Time L" => {
            "Left delay time. Ignored while Delay Sync is on, which takes its time from \
             Delay Div L instead."
        }
        "Delay Time R" => {
            "Right delay time. Ignored while Delay Sync is on, and overridden by Delay \
             Link L/R."
        }
        "Delay Sync" => {
            "Takes the delay times from the host tempo and the Div controls instead of \
             the time sliders. Falls back to 120 bpm when the host reports no tempo, \
             which it may do with the transport stopped."
        }
        "Delay Div" => "The note division the time follows while Delay Sync is on.",
        "Delay Div L" => "Left note division while Delay Sync is on.",
        "Delay Div R" => {
            "Right note division while Delay Sync is on. Overridden by Delay Link L/R."
        }
        "Delay Link L/R" => {
            "Makes the right side copy the left, whether the times are synced or free."
        }
        "Delay Offset" => {
            "Moves where the line is heard later by a fraction of the time, while the loop \
             keeps the time: the first arrival is late and the repeats keep their spacing. \
             At zero the line is heard where it is fed back."
        }
        "Delay Offset L" => {
            "Shifts the left time by a proportion of itself. A proportion rather than a \
             fixed number of milliseconds, so under sync it stays a fraction of the beat \
             instead of drifting against the tempo."
        }
        "Delay Offset R" => {
            "Shifts the right time by a proportion of itself. Under sync this is swing: \
             the right side lands off the grid by a fixed fraction of the beat."
        }
        "Delay Feedback" => {
            "How much of each repeat returns to the line's input, which is how many repeats \
             there are and how long they last. Where there are two lines it is the left \
             one's, and both lines' while Feedback Link is on."
        }
        "Delay Feedback R" => {
            "Feedback for the right line alone. Separate from the left so two sides with \
             different times can still decay over the same span."
        }
        "Feedback Link R to L" => "Makes the right line's feedback follow the left's.",
        "Delay Cross-feed" => {
            "How much each line feeds the other rather than itself. Given an asymmetry to \
             work with, the input pushed into one line or the two sides at different \
             times, this is what makes the repeats alternate across the stereo field."
        }
        "Delay Cross-feed R" => {
            "How much the right line is written from the left, where Cross L is how much \
             the left is written from the right. The two need not agree: at full one way \
             and none the other, one side keeps its own repeats and the other only echoes \
             them, a lap behind. Turn Link Cross-feed off to reach it."
        }
        "Cross-feed Link R to L" => {
            "Holds the right cross-feed at the left's, which is the symmetric figure every \
             delay has: the sides either stay apart or swap. Off, the two are set \
             separately."
        }
        "Delay Damping" => {
            "Low-pass inside the delay's feedback path, so every repeat is darker than \
             the last. Scaled further by Character Device."
        }
        "Delay Diffusion" => {
            "Smears each repeat in time, so a clean echo becomes a soft one and then a \
             wash. It is in the feedback path, so the smearing accumulates: the first \
             repeat is sharp and the last is a cloud. The repeats stay where the Time \
             knob put them whatever this is set to."
        }
        "Delay Input" => {
            "At zero the delay hears the dry signal as it is. At full, everything enters \
             the left line and nothing enters the right, giving cross-feed something to \
             bounce: that asymmetry is what makes a ping-pong. The left level holds \
             across the sweep, so turning it up does not change how loud the first \
             repeat is."
        }
        _ => return None,
    })
}
