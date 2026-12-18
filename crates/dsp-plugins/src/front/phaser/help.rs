//! Hover text for the Phaser's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Notches" => {
            "How many nulls the cascade makes. Notches and not stages, because a null \
             needs two allpass sections — each is a quarter turn at its own break \
             frequency — so an odd stage count has nowhere to put the leftover."
        }
        "Notch Centre" => {
            "Where the nulls sit when the sweep is at rest. The cascade's nulls fall \
             where its phase passes an odd half turn, which is arctan in frequency: they \
             are not evenly spaced, and no delay produces the ratios they land on."
        }
        "Notch Span" => {
            "How far the sweep carries the nulls, in octaves rather than hertz. The \
             sweep is geometric, so a span that is right down low is inaudible up high \
             if it is written as a frequency."
        }
        "Notch Rate" => "How fast the nulls sweep.",
        "Notch Sync" => {
            "Take the rate from the host's tempo instead of the Rate knob. The knob then \
             shows the division driving it."
        }
        "Notch Div" => {
            "Which note length one sweep lasts, when Sync is on. A division faster than \
             the Rate knob can reach lands on its top end."
        }
        "Notch Shape" => "The waveform the nulls are swept with.",
        "Notch Skew" => {
            "Leans the sweep so the climb and the fall take unequal time, without \
             putting a corner in it."
        }
        "Notch Bias" => {
            "Which end of the sweep the nulls loiter at. Positive sits high and dips; \
             negative sits low and rises. It moves the resting place without widening the \
             span, so the end it leans away from stops quite reaching."
        }
        "Notch Jitter" => {
            "How much of the sweep is drift rather than oscillator. A little unsettles a \
             cycle the ear has learned; all the way is no cycle left at all."
        }
        "Notch Feedback" => {
            "Returns the cascade's output to its own input, which sharpens the nulls and \
             raises resonant peaks between them. The difference between a phaser you \
             notice and one you do not."
        }
        "Notch Depth" => {
            "How much of the cascade is summed against the dry. A sum rather than a \
             crossfade, because the notches *are* the interference between the two: at \
             full wet an allpass cascade passes everything and there are no notches at \
             all. Zero is the input untouched."
        }
        "Notch Phase" => {
            "How far apart in the cycle the two sides sweep. Half a turn is full \
             opposition: one side's notches are climbing while the other's fall."
        }
        _ => return None,
    })
}
