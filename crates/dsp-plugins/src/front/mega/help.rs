//! Hover text for the Mega's own controls: the pair of engines.
//!
//! Everything else on its panel is a control the Multitap has too, explained beside the
//! component they share.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Engine A Level" | "Engine B Level" => {
            "How much of this engine reaches the output. The two engines run in parallel and \
             neither hears the other, so these balance two patterns rather than feeding one \
             into the next."
        }
        _ => return None,
    })
}
