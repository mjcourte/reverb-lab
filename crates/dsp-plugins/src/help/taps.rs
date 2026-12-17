//! The tap grid: four reads on one line, each with its own place, level and image.
//!
//! `TapEngine` is the Multitap's and the Mega nests it twice, so one entry answers for
//! both grids. `Taps`, `Tap Spacing` and `Tap Decay` are the spine the grid replaced; they
//! stay in `params/early.rs` and no panel offers them.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Tap 1 Spacing" | "Tap 2 Spacing" | "Tap 3 Spacing" | "Tap 4 Spacing" => {
            "Where this tap reads, as a multiple of the delay time added to the base read. \
             Zero is the tap the delay always had. Positive reads later, filling the time \
             after the first repeat: a train. Negative reads earlier on the same line, \
             which puts the delay time at the end of the figure rather than its first step \
             — so each lap repeats the pattern instead of averaging it into a wash. That is \
             the circular delay sound."
        }
        "Tap 1 Level" | "Tap 2 Level" | "Tap 3 Level" | "Tap 4 Level" => {
            "How loud this tap is heard. Independent of Send, because a tap can be trimmed \
             at the output and still feed the loop whole."
        }
        "Tap 1 Pan" | "Tap 2 Pan" | "Tap 3 Pan" | "Tap 4 Pan" => {
            "Where this tap sits once Tap Spread is up; at zero Spread it is not heard at \
             all. Two taps hard apart and a third in the centre is what makes a group of \
             arrivals read as coming round rather than marching away."
        }
        "Tap 1 Send" | "Tap 2 Send" | "Tap 3 Send" | "Tap 4 Send" => {
            "How much of this tap goes back into the loop as well as to the output. A share \
             of the feedback rather than an addition to it, so the loop's own length and \
             stability do not move however many taps send. It reaches a different sound \
             from the layout above: a train that multiplies rather than one that circulates."
        }
        "Tap 1 Cross Send" | "Tap 2 Cross Send" | "Tap 3 Cross Send" | "Tap 4 Cross Send" => {
            "How much of this tap goes into the other engine's loop instead of its own. \
             Weighed against this tap's own Send in the same budget, so raising one takes \
             from the other rather than adding: the pair cannot run away whatever the \
             eight knobs say. What it buys is each engine's pattern turning up in the \
             other's train."
        }
        "Tap 1 Depth" | "Tap 2 Depth" | "Tap 3 Depth" | "Tap 4 Depth" => {
            "This tap's share of the sweep depth. One is the depth the line was given and \
             zero holds the tap still while the others move. Four taps at different depths \
             are four voices rather than four echoes, which is the layout a chorus wants."
        }
        "Tap 1 Phase" | "Tap 2 Phase" | "Tap 3 Phase" | "Tap 4 Phase" => {
            "Where this tap reads the shared sweep, in turns. The taps share one \
             oscillator, so spreading them around it is what makes them swing against each \
             other: thirds for three voices, quarters for four."
        }
        "Tap Spread" => {
            "How much of the pattern's stereo image comes from the taps' own positions \
             rather than from where the input already sits. At zero a tap is heard where \
             its line is; at full the pattern makes the image."
        }
        "Taps" => {
            "How many places the delay is heard from, counting the one it always had. \
             Each extra tap is read from the same line and never fed back, so adding \
             them cannot change the loop or its stability."
        }
        "Tap Spacing" => {
            "How far apart the taps sit, as a multiple of the delay time, and which side \
             of the first repeat they fill. Positive spreads them after it: a train of \
             echoes. Negative fills the time before it, so the delay time is the end of \
             the figure rather than its first step, and each lap repeats the figure \
             instead of averaging it into a wash. That is the circular delay sound."
        }
        "Tap Decay" => {
            "How far each tap falls below the one before it, which is what keeps a long \
             train in proportion. At zero every tap is as loud as the first."
        }
        _ => return None,
    })
}
