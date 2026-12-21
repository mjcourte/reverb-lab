//! Hover text for the Settle's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Low" => {
            "The bottom of the band it may act in. Below this nothing moves, whatever \
             the detector finds there."
        }
        "High" => {
            "The top of the band it may act in. Set Low above High and it acts nowhere. \
             Both bounds open gradually, over one auditory bandwidth."
        }
        "Amount" => {
            "How hard and how fast, together. At nothing the plugin is out of the signal \
             path. The top is deliberately too much; most of what is useful is in the \
             lower half."
        }
        "Speed" => {
            "Faster or slower than Amount chose, without touching how deep it cuts. No \
             setting can outrun a band's own ring time, so the high bands stay the quick \
             ones."
        }
        "Delta" => {
            "Play what is being taken away instead of what is left. The bands you hear \
             are the ones it is cutting, at the level it is cutting them."
        }
        _ => return None,
    })
}
