//! Human-readable starting points, as resolved settings.
//!
//! The parameter space is continuous and largely unnamed, which is the point of the
//! design but makes it hard to explore: the interesting sounds are regions, and nothing
//! tells you where they are. These are coordinates with names on them.
//!
//! They live here rather than in the plugin because a preset is a description of the
//! instrument, not of a control surface, and because a description that cannot be
//! measured is how two notes came to quote mixing times that reproduce under no method
//! available (R52, R53). `reverb-measure --bin presets` plays every one of these through
//! the engine the plugin plays.
//!
//! Each literal is [`Settings::base`] plus what it overrides, so the source stays short
//! while the result stays complete. The reverb presets sit on the coordinates of the
//! measured landmarks in [`crate::regions`], so "Hall" here and Hall there are the same
//! place; their decay times come from each region's `suggested_t60`, which the region
//! metric deliberately excludes, since decay is independent of where you are on the
//! spine.
//!
//! **What a preset does not say** is anything only a control surface needs: which range a
//! time was typed into, whether a side was linked, which division a synced time came
//! from. The plugin keeps those (see its `parameter_space`), because two settings that
//! resolve to the same figures are the same sound however they were reached. The four
//! monitoring controls — the two mutes and the two solos — are exempt for a different
//! reason, which that module gives.

use crate::character::Flavour;
use crate::engine::Levels;
use crate::settings::Channels;
use crate::{Settings, Topology};

/// A named point in the space, with the sentence that says what it is for.
#[derive(Clone, Debug)]
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub settings: Settings,
}

/// Every preset, grouped loosely from delay to reverb.
pub fn all() -> Vec<Preset> {
    vec![
        Preset {
            name: "Micropitch",
            note: "Nine cents apart, short delays, no reverb. Width from disagreement.",
            settings: Settings {
                delay_damping_hz: 14000.0,
                delay_ms: (12.0, 18.0),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.45,
                    output_gain: 1.0,
                },
                micropitch_mix: 1.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Bucket Brigade",
            note: "Analog BBD. Brightness follows the delay time, as the clock does.",
            settings: Settings {
                character: 0.85,
                decay_secs: 1.1,
                delay_damping_hz: 9000.0,
                delay_ms: (320.0, 320.0),
                feedback: (0.55, 0.55),
                flavour: Flavour::Analog,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.18,
                    mix: 0.35,
                    output_gain: 1.0,
                },
                ..Settings::base()
            },
        },
        Preset {
            name: "Lo-Fi Digital",
            note: "8-bit in the loop. The grain accumulates as the repeats decay.",
            settings: Settings {
                character: 0.8,
                delay_damping_hz: 12000.0,
                delay_ms: (250.0, 250.0),
                feedback: (0.6, 0.6),
                flavour: Flavour::Digital,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.4,
                    output_gain: 1.0,
                },
                ..Settings::base()
            },
        },
        Preset {
            name: "Slapback",
            note: "One short repeat, both sides together. No reverb at all.",
            settings: Settings {
                character: 0.25,
                delay_damping_hz: 6000.0,
                delay_ms: (115.0, 115.0),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.34,
                    output_gain: 1.0,
                },
                lines: 4,
                ..Settings::base()
            },
        },
        Preset {
            name: "Ping Pong Delay",
            note: "Input to one side, full cross-feed: repeats alternate.",
            settings: Settings {
                crossfeed: 1.0,
                delay_damping_hz: 6000.0,
                delay_input_focus: 1.0,
                delay_ms: (300.0, 300.0),
                feedback: (0.55, 0.55),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.35,
                    output_gain: 1.0,
                },
                lines: 4,
                topology: Topology::PingPong,
                ..Settings::base()
            },
        },
        Preset {
            name: "Dual Mono Delay",
            note: "Tempo-locked 1/4 and 1/8D, matched tails, sides never mix.",
            settings: Settings {
                channels: Channels::DualMono,
                delay_ms: (500.0, 375.0),
                feedback: (0.6, 0.682),
                group_separation: 1.0,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.45,
                    mix: 0.32,
                    output_gain: 1.0,
                },
                topology: Topology::Rings { groups: 2 },
                ..Settings::base()
            },
        },
        Preset {
            name: "Tape Echo",
            note: "Darker repeats with a little wobble.",
            settings: Settings {
                character: 0.6,
                decay_secs: 1.2,
                delay_damping_hz: 3200.0,
                delay_ms: (280.0, 280.0),
                density: 0.5,
                feedback: (0.62, 0.62),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.25,
                    delay_level: 1.0,
                    late_level: 0.12,
                    mix: 0.34,
                    output_gain: 1.0,
                },
                mod_depth_ms: 0.59999996,
                mod_rate_hz: 0.55,
                post_hp_hz: 90.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Dotted 8th (sync)",
            note: "Tempo-synced dotted eighth, the classic rhythmic delay.",
            settings: Settings {
                decay_secs: 1.4,
                delay_damping_hz: 7000.0,
                delay_ms: (375.0, 375.0),
                feedback: (0.45, 0.45),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.25,
                    mix: 0.3,
                    output_gain: 1.0,
                },
                ..Settings::base()
            },
        },
        Preset {
            name: "Circulating Delay",
            note: "Ring topology, one injection point: taps walk the field.",
            settings: Settings {
                decay_secs: 4.0,
                density: 0.1,
                late_input_focus: 1.0,
                late_mod_depth: 0.0,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.4,
                    output_gain: 1.0,
                },
                lines: 8,
                predelay_ms: 0.0,
                size: 1.6,
                tone: 0.7,
                topology: Topology::PingPong,
                ..Settings::base()
            },
        },
        Preset {
            name: "Chorus",
            note: "Short modulated delay, no feedback.",
            settings: Settings {
                delay_ms: (18.0, 24.0),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.5,
                    output_gain: 1.0,
                },
                lines: 4,
                mod_depth_ms: 1.5,
                mod_rate_hz: 0.8,
                ..Settings::base()
            },
        },
        Preset {
            name: "Flange",
            note: "Very short delay, deep sweep, high feedback.",
            settings: Settings {
                delay_ms: (3.0, 3.0),
                feedback: (0.5, 0.5),
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 1.0,
                    late_level: 0.0,
                    mix: 0.5,
                    output_gain: 1.0,
                },
                lines: 4,
                mod_depth_ms: 1.4,
                mod_stereo_phase_turns: 0.0,
                ..Settings::base()
            },
        },
        Preset {
            name: "Ambience",
            note: "Short and bright. Space without a tail.",
            settings: Settings {
                decay_secs: 0.3,
                density: 0.55,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.22,
                    output_gain: 1.0,
                },
                predelay_ms: 8.0,
                size: 0.6,
                tone: 0.7,
                ..Settings::base()
            },
        },
        Preset {
            name: "Room",
            note: "Small, neutral, unobtrusive.",
            settings: Settings {
                decay_secs: 0.8,
                density: 0.68,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.25,
                    output_gain: 1.0,
                },
                predelay_ms: 12.0,
                size: 0.8,
                ..Settings::base()
            },
        },
        Preset {
            name: "Chamber",
            note: "Denser and longer than a room.",
            settings: Settings {
                decay_secs: 1.5,
                density: 0.8,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.34,
                    output_gain: 1.0,
                },
                post_hp_hz: 70.0,
                post_lp_hz: 8000.0,
                predelay_ms: 18.0,
                size: 1.1,
                tone: 0.4,
                ..Settings::base()
            },
        },
        Preset {
            name: "Plate",
            note: "Very dense, small, bright. The quickest of these to become noise.",
            settings: Settings {
                decay_secs: 2.2,
                density: 0.97,
                post_hp_hz: 80.0,
                predelay_ms: 4.0,
                size: 0.7,
                tone: 0.8,
                ..Settings::base()
            },
        },
        Preset {
            name: "Hall",
            note: "Large and darker. Slower to mix than the plate.",
            settings: Settings {
                decay_secs: 2.6,
                density: 0.85,
                post_hp_hz: 90.0,
                post_lp_hz: 6000.0,
                predelay_ms: 28.0,
                size: 1.6,
                tone: 0.25,
                ..Settings::base()
            },
        },
        Preset {
            name: "Cathedral",
            note: "As large and dark as it goes, with a longer bottom end.",
            settings: Settings {
                decay_secs: 6.0,
                density: 0.95,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.35,
                    output_gain: 1.0,
                },
                post_hp_hz: 100.0,
                post_lp_hz: 2200.0,
                predelay_ms: 40.0,
                size: 2.0,
                tone: 0.17,
                ..Settings::base()
            },
        },
        Preset {
            name: "Cloud",
            note: "Cathedral held far longer: a slow, wide, drifting wash.",
            settings: Settings {
                decay_secs: 14.0,
                late_mod_rate: 0.25,
                levels: Levels {
                    input_to_delay: 1.0,
                    input_to_reverb: 1.0,
                    send: 0.0,
                    delay_level: 0.0,
                    late_level: 1.0,
                    mix: 0.5,
                    output_gain: 1.0,
                },
                post_hp_hz: 110.0,
                post_lp_hz: 3500.0,
                predelay_ms: 60.0,
                size: 2.0,
                tone: 0.35,
                ..Settings::base()
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::MAX_LINES;

    #[test]
    fn every_preset_is_named_described_and_distinct() {
        let all = all();
        assert!(all.len() >= 10, "only {} presets", all.len());
        let mut names: Vec<&str> = all.iter().map(|p| p.name).collect();
        for p in &all {
            assert!(!p.name.is_empty(), "a preset has no name");
            assert!(!p.note.is_empty(), "{} has no description", p.name);
        }
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "duplicate preset name");
    }

    #[test]
    fn no_preset_asks_the_engine_for_something_it_cannot_do() {
        // The engine clamps rather than complaining, so an illegal setting is not a crash
        // but a preset that sounds like something nobody chose. The feedback bound is the
        // one that matters most: at or above unity a delay does not decay.
        for p in all() {
            let s = &p.settings;
            let n = p.name;
            assert!(
                s.lines >= 1 && s.lines <= MAX_LINES,
                "{n}: {} lines",
                s.lines
            );
            assert!(s.delay_ms.0 > 0.0 && s.delay_ms.1 > 0.0, "{n}: zero delay");
            assert!(
                s.feedback.0.abs() < 1.0 && s.feedback.1.abs() < 1.0,
                "{n}: feedback {:?} does not decay",
                s.feedback
            );
            assert!(s.decay_secs > 0.0, "{n}: no decay");
            assert!(s.size > 0.0, "{n}: zero size");
            assert!(
                (0.0..=1.0).contains(&s.density),
                "{n}: density {}",
                s.density
            );
            assert!((0.0..=1.0).contains(&s.tone), "{n}: tone {}", s.tone);
            assert!(
                s.post_hp_hz < s.post_lp_hz,
                "{n}: the post filters cross at {} / {}",
                s.post_hp_hz,
                s.post_lp_hz
            );
            assert!(
                s.predelay_ms >= 0.0 && s.predelay_ms <= 500.0,
                "{n}: predelay {} ms",
                s.predelay_ms
            );
        }
    }

    #[test]
    fn a_preset_can_be_played_without_touching_a_parameter() {
        // The whole point of R53: a preset is a config, so applying one and running audio
        // through it needs nothing from the plugin crate.
        let mut engine = crate::Engine::new(48_000.0, 64, 2.0, 0.5);
        for p in all() {
            let routing = p.settings.apply_to(&mut engine);
            engine.clear();
            let mut left = vec![0.0f32; 64];
            let mut right = vec![0.0f32; 64];
            left[0] = 1.0;
            engine.process_in_place(&routing, &mut left, &mut right);
            let out: f32 = left.iter().chain(right.iter()).map(|s| s.abs()).sum();
            assert!(out.is_finite() && out > 0.0, "{} is silent", p.name);
        }
    }
}
