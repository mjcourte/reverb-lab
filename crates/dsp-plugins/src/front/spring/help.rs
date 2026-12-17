//! Hover text for the Spring's controls.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Tank Size" => {
            "How long the springs are, all three together. A bigger tank takes longer to \
             answer and spreads each splash further; a small one is stiff and quick. It \
             is the one physical property of a tank worth reaching, which is why it is \
             the only control here that is about the tank itself."
        }
        "Tank Drive" => {
            "How hard the two amplifier stages either side of the tank are run. The first \
             drives the input transducer and the second reads the pickup; at zero both \
             are a wire. Up, the tank clanks the way a real one does when the amplifier \
             in front of it is working."
        }
        "Emphasis" => {
            "Lifts the top before the tank and puts it back after. Two things at once: it \
             buries the tank's own hiss under the matching cut on the way out, and \
             because the lift lands before the driver, a bright transient hits the \
             distortion harder than its level alone would suggest. It is how sharply the \
             tank cracks."
        }
        "Spring Mix" => "Dry against the tank, for the whole plugin.",
        _ => return None,
    })
}
