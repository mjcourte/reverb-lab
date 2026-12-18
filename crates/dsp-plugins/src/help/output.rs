//! The output stage every plugin ends with: what arrives, the blend, the level and the
//! post filters.
//!
//! `Channel Mode` and `Input` are one control under two names, which is as many as a
//! control gets: the output level is `Out Gain` on all thirteen, from one builder in
//! `params/output.rs`, so there is one entry for it here.

pub(crate) fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        "Channel Mode" | "Input" => {
            "Whether the two incoming channels are summed before they enter. Mono is the \
             usual choice on a mono source, and costs nothing there. It decides what \
             arrives and nothing else: the image belongs to the pans, the width and the \
             cross-feed."
        }
        "Mix" => "Dry against wet for the whole plugin, after every stage it has.",
        "Out Gain" => {
            "Level at the very end of this plugin, after everything else. Not touched by \
             a preset: a preset is a sound, and the level is set for the track."
        }
        "Output Mode" => {
            "Insert or Send, for where this plugin sits. Send sets Mix to full, Out Gain \
             to 0 dB and any Dry to nothing, and while it holds, a preset leaves those \
             controls alone. The knobs still turn. Insert puts back what they were."
        }
        "Wet High-pass" => {
            "Rolls the bass out of the wet signal, and only the wet signal. The dry path \
             never reaches it, so this thins the effect against the source rather than \
             thinning the track. It is the control a chorus on a bass wants: dry and \
             swept copy beat hardest at the bottom, where the ear hears the level move."
        }
        "Wet Low-pass" => {
            "Rolls the top off the wet signal. Outside every feedback loop, so unlike \
             Damping it takes the same amount off every repeat instead of a little more \
             on each lap, and moving it cannot change how long a tail lasts. The quickest \
             cure for digital hiss in a tail, because it sits after the stage that makes it."
        }
        "Ceiling" => {
            "A brickwall the output cannot pass, after everything including Output. It is \
             insurance rather than a sound: nothing else here bounds the level, and \
             feedback with Character, or Freeze, can push the wet well past unity. There \
             is no bypass because 0 dB is one — at that setting the only thing it catches \
             is a sample that would have clipped. The attack is instant and there is no \
             lookahead, so a sustained overload distorts rather than ducking smoothly."
        }
        _ => return None,
    })
}
