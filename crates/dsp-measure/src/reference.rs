//! Engine settings that are measured against and that no panel ships any more.
//!
//! These were core presets until the presets went to the panels that draw them (ADR-0053).
//! The sounds moved to the Modulation and Mono Delay front ends, re-cut as those front ends'
//! own presets in `dsp-plugins`, which this crate does not depend on. The bins that asked
//! questions *of the engine* through them still need the engine settings, and the figures
//! their headers and READMEs quote were taken through exactly these, so they are kept here
//! as fixed references rather than looked up by a name that can disappear.
//!
//! Each is a function and not a name, so a reference that goes away is a compile error in
//! the bin that wanted it rather than a panic when it runs.

use dsp_core::util::db_to_lin;
use dsp_core::{Levels, Settings, Topology};

/// The delay half alone, at `mix`: both feeds in, the network silent.
fn delay_only(mix: f32, gain_db: f32) -> Levels {
    Levels {
        input_to_delay: 1.0,
        input_to_reverb: 1.0,
        send: 0.0,
        delay_level: 1.0,
        late_level: 0.0,
        mix,
        output_gain: db_to_lin(gain_db),
        ..Levels::default()
    }
}

/// The network alone, at an even mix.
fn network_only() -> Levels {
    Levels {
        input_to_delay: 0.0,
        input_to_reverb: 1.0,
        send: 0.0,
        delay_level: 0.0,
        late_level: 1.0,
        mix: 0.5,
        output_gain: db_to_lin(4.4),
        ..Levels::default()
    }
}

/// One short repeat with both sides together and a little tape on it, no reverb.
pub fn slapback() -> Settings {
    let mut s = Settings {
        levels: delay_only(0.34, 2.6),
        lines: 4,
        ..Settings::base()
    };
    let a = &mut s.early[0];
    a.time_ms = (115.0, 115.0);
    a.damping_hz = 6_000.0;
    a.character = 0.25;
    s
}

/// A short modulated delay with no feedback: what the stereo delay calls a chorus.
pub fn chorus() -> Settings {
    let mut s = Settings {
        levels: delay_only(0.5, 3.1),
        lines: 4,
        ..Settings::base()
    };
    let a = &mut s.early[0];
    a.time_ms = (18.0, 24.0);
    a.mod_depth_ms = 1.5;
    a.mod_rate_hz = 0.8;
    s
}

/// A very short delay, a deep sweep with the sides in phase, and high feedback.
pub fn flange() -> Settings {
    let mut s = Settings {
        levels: delay_only(0.5, 2.6),
        lines: 4,
        ..Settings::base()
    };
    let a = &mut s.early[0];
    a.time_ms = (3.0, 3.0);
    a.feedback = (0.5, 0.5);
    a.mod_depth_ms = 1.4;
    a.mod_stereo_phase_turns = 0.0;
    s
}

/// The network as a chorus: several detuned voices and no tail.
///
/// The low-pass at 12 kHz is the bandwidth of the SPX-90 the sound is named for, and the
/// one fact about that hardware this setting claims.
pub fn symphonic() -> Settings {
    Settings {
        post_lp_hz: 12_000.0,
        decay_secs: 0.08,
        density: 0.15,
        size: 0.25,
        lines: 8,
        predelay_ms: 0.0,
        late_mod_depth: 1.5,
        late_mod_rate: 0.8,
        levels: network_only(),
        tone: 0.75,
        ..Settings::base()
    }
}

/// The network's voices placed across the field in four rings, each sweeping on its own.
pub fn tri_stereo() -> Settings {
    Settings {
        decay_secs: 0.08,
        density: 0.15,
        size: 0.25,
        lines: 8,
        topology: Topology::Rings { groups: 4 },
        group_separation: 1.0,
        predelay_ms: 0.0,
        late_mod_depth: 1.5,
        late_mod_rate: 0.8,
        levels: network_only(),
        tone: 0.75,
        ..Settings::base()
    }
}
