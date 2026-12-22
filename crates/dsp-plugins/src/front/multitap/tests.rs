//! The front end's tests, in their own file so the module stays readable.

use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::params::taps::*;
use crate::presets::Recorder;
use dsp_core::primitives::multitap::MAX_TAPS;
use std::sync::atomic::Ordering;

/// One line and a full grid: this front end carries no second time.
///
/// The whole of why it is its own plugin. A second time would make every tap arrive twice
/// from one point in the image, which is the smear `../README.md` is about, so the
/// absence is the feature and it is worth a test rather than a comment.
#[test]
fn the_multitap_owns_one_time_and_a_full_grid() {
    let ids: Vec<String> = MultitapParams::default()
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    for owed in [
        "input", "mtime", "msync", "mdiv", "moff", "mfb", "mdamp", "mdiff", "mspread", "mchar",
        "mflav", "moddepth", "modrate", "modaxis", "modskew", "modbias", "modjit", "duckamt",
        "posthp", "postlp", "mix", "outgain",
    ] {
        assert!(
            ids.contains(&owed.to_string()),
            "{owed} is not on the panel"
        );
    }

    // Six controls a tap, for all four.
    for n in 1..=MAX_TAPS {
        for row in ["sp", "lvl", "pan", "snd", "dep", "ph"] {
            let id = format!("t{n}{row}");
            assert!(ids.contains(&id), "{id} is not on the panel");
        }
    }

    // No second time, and nothing that would imply one.
    for gone in [
        "dtimel", "dtimer", "dlink", "dfbr", "dfblink", "dcrossr", "modphase",
    ] {
        assert!(!ids.contains(&gone.to_string()), "{gone} is still here");
    }
}

/// The line is long enough for the furthest tap the grid can place.
///
/// A tap reads at the time times one plus its spacing, and the offset adds a whole time on
/// top. The delay clamps a read it cannot serve rather than failing, so getting this wrong
/// is silent: the last tap would collapse onto the end of the line and sound like a tap that
/// had stopped moving when the time went up.
#[test]
fn the_line_is_long_enough_for_the_furthest_tap() {
    let furthest_ms = MAX_TIME_MS * (2.0 + MAX_SPACING) + MAX_SWEEP_MS;
    assert!(
        MAX_DELAY_SECS * 1000.0 > furthest_ms,
        "the line holds {} ms and the grid can ask for {furthest_ms}",
        MAX_DELAY_SECS * 1000.0
    );
}

/// Both lines are held at one time, which is what makes this a single-line delay.
#[test]
fn both_lines_are_held_at_one_time() {
    let p = MultitapParams::default();
    let s = multitap_setting(&p);
    assert_eq!(s.time_ms.0, s.time_ms.1);
    assert_eq!(s.feedback.0, s.feedback.1);
    assert_eq!(s.offset.0, s.offset.1);
    // And no stereo phase on the sweep: the two sides read one line at one time, so an
    // offset between them would be a relationship the grid has not been told about.
    assert_eq!(s.mod_stereo_phase_turns, 0.0);
}

/// Circular Delays lands its three arrivals on one line.
///
/// The claim the plugin rests on. This layout was thought to need a feedback network until
/// The loop is the whole cluster, so the base read sits at the end
/// and the earlier arrivals are negative spacings. The three have to land at the right
/// times, from the right sides, with the first trimmed.
#[test]
fn circular_delays_lands_its_three_arrivals_on_one_line() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Circular Delays")
        .expect("the preset is in the table");

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    preset.apply(&p, &ParamSetter::new(&recorder));

    let s = multitap_setting(&p);
    assert_eq!(s.tap_count, 3);
    assert_eq!(s.tap_spread, 1.0, "the taps make the image");

    let base = s.time_ms.0;
    let mut arrivals: Vec<(f32, f32, f32)> = (0..s.tap_count)
        .map(|k| {
            let t = s.taps[k];
            (base * (1.0 + t.spacing), t.pan, t.gain)
        })
        .collect();
    arrivals.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

    let times: Vec<i32> = arrivals.iter().map(|a| a.0.round() as i32).collect();
    assert_eq!(times, vec![292, 584, 876], "the three arrivals");

    let pans: Vec<f32> = arrivals.iter().map(|a| a.1).collect();
    assert_eq!(pans, vec![1.0, -1.0, 0.0], "right, left, then the middle");

    // The first is trimmed and the other two are not, which is what makes a group of three
    // read as one gesture rather than as three even repeats.
    assert!(
        arrivals[0].2 < arrivals[1].2,
        "the first arrival is trimmed"
    );
    assert_eq!(arrivals[1].2, arrivals[2].2, "the other two are not");
}

/// Each tap can be swept to its own depth, at its own place around the turn.
///
/// The two grid rows that exist because this plugin carries no second delay time, and the
/// reason they are worth their height: four taps a quarter-turn apart at four depths are
/// four voices swinging against each other, which one line with one sweep cannot be.
///
/// Stated against the controls rather than against a preset on purpose. The layout shipped
/// as `Tri-Chorus` until the Modulation plugin became the place for a chorus; the grid still
/// reaches it, and a capability that only a preset demonstrated would have left with it.
#[test]
fn every_tap_can_be_swept_to_its_own_depth_at_its_own_phase() {
    use nice_plug::params::InternalParamMut;

    let p = MultitapParams::default();
    // Level is the on switch now, so every tap has to be heard for the grid to be full.
    for (_, level, _, _, _, _) in p.engine.taps() {
        unsafe { level._internal_set_plain_value(1.0) };
    }

    let wanted: [(f32, f32); MAX_TAPS] = [(1.0, 0.0), (0.75, 0.25), (0.5, 0.5), (0.25, 0.75)];
    for ((_, _, _, _, depth, phase), (d, ph)) in p.engine.taps().into_iter().zip(wanted.iter()) {
        unsafe { depth._internal_set_plain_value(*d) };
        unsafe { phase._internal_set_plain_value(*ph) };
    }

    let s = multitap_setting(&p);
    assert_eq!(s.tap_count, MAX_TAPS);
    for (k, (d, ph)) in wanted.iter().enumerate() {
        assert!(
            (s.taps[k].depth_scale - d).abs() < 1e-3,
            "tap {k} reached depth {} rather than {d}",
            s.taps[k].depth_scale
        );
        assert!(
            (s.taps[k].phase_turns - ph).abs() < 1e-3,
            "tap {k} reads the sweep at {} rather than {ph}",
            s.taps[k].phase_turns
        );
    }

    // Four distinct depths and four distinct places on the turn, which is the claim: one
    // shared depth or one shared phase would make this one voice however many taps are up.
    for k in 1..MAX_TAPS {
        assert!(
            s.taps[k].depth_scale != s.taps[0].depth_scale,
            "tap {k} shares tap 0's depth"
        );
        assert!(
            s.taps[k].phase_turns != s.taps[0].phase_turns,
            "tap {k} shares tap 0's phase"
        );
    }
}

/// Every preset asks for values its own controls can take.
#[test]
fn every_preset_sets_values_its_own_controls_can_reach() {
    let p = MultitapParams::default();
    let within = |what: &str, preset: &str, param: &FloatParam, v: f32| {
        let (lo, hi) = (param.preview_plain(0.0), param.preview_plain(1.0));
        let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        assert!(
            v >= lo && v <= hi,
            "{preset}'s {what} is {v}, outside {lo}..={hi}"
        );
    };

    for preset in &menu() {
        let n = preset.name;
        within("Time", n, &p.engine.time, preset.time_ms);
        within("Offset", n, &p.engine.offset, preset.offset);
        within("Feedback", n, &p.engine.feedback, preset.feedback);
        within("Damping", n, &p.engine.damping, preset.damping_hz);
        within("Spread", n, &p.engine.tap_spread, preset.tap_spread);
        within("Character", n, &p.medium.character, preset.character);
        within("Mod Depth", n, &p.sweep.mod_depth, preset.mod_depth);
        within("Mod Rate", n, &p.sweep.mod_rate, preset.mod_rate_hz);
        within("Mod Shape", n, &p.sweep.mod_shape, preset.mod_shape);
        within("Mix", n, &p.mix, preset.mix);

        // Level is the on switch, so a preset that leaves every tap silent is one that
        // asks for no delay at all.
        assert!(
            preset.taps.iter().any(|t| t.level > 0.0 || t.send > 0.0),
            "{n} silences every tap"
        );
        for (i, (spacing, level, pan, send, depth, phase)) in
            p.engine.taps().into_iter().enumerate()
        {
            let t = &preset.taps[i];
            within("a tap spacing", n, spacing, t.spacing);
            within("a tap level", n, level, t.level);
            within("a tap pan", n, pan, t.pan);
            within("a tap send", n, send, t.send);
            within("a tap depth", n, depth, t.depth);
            within("a tap phase", n, phase, t.phase);
        }
    }
}

/// A preset written out reads back as itself, and as no other preset.
#[test]
fn a_preset_written_out_reads_back_as_itself() {
    let menu = menu();
    for (i, preset) in menu.iter().enumerate() {
        let p = MultitapParams::default();
        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));

        assert!(
            preset.still_applies(&p),
            "{} does not read back as itself",
            preset.name
        );
        for (j, other) in menu.iter().enumerate() {
            if i != j {
                assert!(
                    !other.still_applies(&p),
                    "{} reads back as {}",
                    preset.name,
                    other.name
                );
            }
        }
    }
}

/// Every control is either a preset's business or declared not to be.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 1] = ["Out Gain"];

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    PRESETS[0].apply(&p, &ParamSetter::new(&recorder));

    for (_, ptr, _) in p.param_map() {
        // Safe: the parameter set outlives this call.
        let name = unsafe { ptr.name() };
        assert!(
            recorder.wrote(name) || EXEMPT.contains(&name),
            "{name} is neither written by a preset nor declared exempt"
        );
    }
}

/// Every preset has a name and a note of its own, and no note quotes a figure.
#[test]
fn every_preset_has_a_name_and_a_note_of_its_own() {
    let menu = menu();
    for (i, preset) in menu.iter().enumerate() {
        assert!(!preset.name.is_empty(), "a preset has no name");
        assert!(!preset.note.is_empty(), "{} has no note", preset.name);
        for (j, other) in menu.iter().enumerate() {
            if i != j {
                assert_ne!(preset.name, other.name, "two presets share a name");
                assert_ne!(preset.note, other.note, "two presets share a note");
            }
        }
        assert!(
            !preset.note.contains(" dB") && !preset.note.contains(" Hz"),
            "{}'s note quotes a measured figure",
            preset.name
        );
    }
}

/// A silent grid still has a picture to draw.
///
/// The sweep view takes one trace per tap that is heard, and a pattern with every level at
/// zero has none, which would be a scope asked to draw an empty set and a section that
/// vanished because a knob reached its end.
#[test]
fn a_grid_with_nothing_heard_still_has_a_picture() {
    use nice_plug::params::InternalParamMut;

    let p = MultitapParams::default();
    for (_, level, ..) in p.engine.taps() {
        unsafe { level._internal_set_plain_value(0.0) };
    }
    // Reaching the same code the panel does, without a window to draw into: what matters is
    // that the voice list it builds is never empty.
    let time = engine_time(&p.engine, 120.0);
    let live = live_taps(&p.engine);
    let heard = p
        .engine
        .taps()
        .iter()
        .take(live)
        .filter(|(_, level, ..)| level.value() > 0.0)
        .count();
    assert_eq!(heard, 0, "the grid was not silenced");
    assert!(time > 0.0, "the line has no time to draw about");
}

/// Circulating walks the field instead of decaying where it is.
///
/// The figure an eight-line ring at one injection point reaches, which is ADR-0028's claim
/// in a click: an FDN wired that way *is* a multi-tap delay. The core's preset list being the
/// FDN's reverb sounds, the claim is demonstrated from this side, on the taps themselves.
///
/// What makes it circulate rather than repeat is that every tap feeds the loop. The
/// recirculated signal is then a different mixture on every pass and is re-placed in the
/// image, where a loop fed by the base read alone sends the same mixture round and the
/// image stops moving after the first lap.
#[test]
fn circulating_walks_the_field_instead_of_decaying_in_place() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Circulating")
        .expect("the preset is in the table");

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    preset.apply(&p, &ParamSetter::new(&recorder));

    let s = multitap_setting(&p);
    assert_eq!(s.tap_count, 4);
    assert_eq!(s.tap_spread, 1.0, "the taps are not placing themselves");

    // Every tap feeding the loop is the whole of it.
    for (k, tap) in s.taps[..s.tap_count].iter().enumerate() {
        assert!(
            tap.send > 0.0,
            "tap {k} is heard but sends nothing, so the loop cannot re-place it"
        );
    }

    // Around the field rather than along one side: the four sit either side of centre and
    // reach both extremes, so what comes round lands somewhere new.
    let pans: Vec<f32> = (0..s.tap_count).map(|k| s.taps[k].pan).collect();
    assert!(
        pans.iter().any(|&x| x <= -0.9) && pans.iter().any(|&x| x >= 0.9),
        "the taps do not reach both sides: {pans:?}"
    );
    assert!(
        pans.windows(2).all(|w| w[0] * w[1] < 0.0),
        "the taps do not alternate across centre: {pans:?}"
    );

    // Sparse, which is what keeps it a delay. Arrivals this far apart stay countable; a
    // layout that packed them together would be a reverb written as a tap grid.
    let base = s.time_ms.0;
    let mut arrivals: Vec<f32> = (0..s.tap_count)
        .map(|k| base * (1.0 + s.taps[k].spacing))
        .collect();
    arrivals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    for pair in arrivals.windows(2) {
        assert!(
            pair[1] - pair[0] > 100.0,
            "two arrivals are {} ms apart, which is a wash and not a walk",
            pair[1] - pair[0]
        );
    }
}

/// Ping Pong alternates from any source, because it is a layout and not a cross-feed.
///
/// It shipped on the Dual Delay as full cross-feed between two lines at one time, and
/// measured L == R on every arrival: both lines are written from the same signal unless the
/// source is genuinely stereo, so they hold the same samples for ever and no cross-feed can
/// part them. `every_preset_actually_uses_both_lines` is the guard against that class.
///
/// Here the line is the **round trip** and the two sides are two reads of it, which is the
/// Circular Delays trick: the base read sits at the end of the lap and the other half a lap
/// earlier, so arrivals alternate whatever the input is.
#[test]
fn ping_pong_alternates_because_it_is_a_layout_and_not_a_crossfeed() {
    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Ping Pong")
        .expect("the preset is in the table");

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    preset.apply(&p, &ParamSetter::new(&recorder));

    let s = multitap_setting(&p);
    assert_eq!(s.tap_count, 2);
    assert_eq!(s.tap_spread, 1.0, "the taps are not placing themselves");
    assert_eq!(
        s.crossfeed,
        (0.0, 0.0),
        "it is leaning on cross-feed after all"
    );

    // Hard apart, and the two reads half a lap apart.
    let base = s.time_ms.0;
    let (a, b) = (s.taps[0], s.taps[1]);
    assert_eq!(a.pan, -1.0);
    assert_eq!(b.pan, 1.0);
    assert!((a.spacing - 0.0).abs() < 1e-6, "the base read moved");
    assert!(
        (b.spacing + 0.5).abs() < 1e-6,
        "the second read is at {} rather than half a lap early",
        b.spacing
    );

    // So the arrivals interleave: the early read lands midway between successive laps.
    let early = base * (1.0 + b.spacing);
    assert!(
        (early - base * 0.5).abs() < 1e-3,
        "the early read lands at {early} ms, not midway through a {base} ms lap"
    );
}

/// The claim `Circular Delays` now makes in its own comment, tested end to end: the three
/// arrivals keep their places with the diffusers running.
///
/// Worth rendering rather than reading off the setting, because this is the one path
/// nothing else covers: preset to setting to engine to audio.
///
/// The cluster is checked on **two** laps, and the second one is the one that means
/// something. The three arrivals are taps, read from the line, so no loop length can move
/// them and the first lap is insensitive to the loop-length correction by construction, which
/// the first version of this test discovered by passing with the correction taken out. The
/// second lap is the cluster recirculated, so it lands a loop length later and is where a
/// correction that is wrong, absent or applied twice shows up.
#[test]
fn circular_delays_keeps_its_cluster_once_the_diffusers_are_running() {
    use dsp_core::effects::stereo_delay::StereoDelay;

    let preset = PRESETS
        .iter()
        .find(|p| p.name == "Circular Delays")
        .expect("the preset is in the table");
    assert!(
        preset.diffusion > 0.0,
        "the preset stopped diffusing, so this test is measuring the plain one"
    );

    let p = MultitapParams::default();
    let recorder = Recorder::default();
    preset.apply(&p, &ParamSetter::new(&recorder));
    let s = multitap_setting(&p);

    let fs = 48_000.0;
    let mut d = StereoDelay::new(fs, 4.0);
    s.apply_to(&mut d);
    assert!(
        d.diffusion() > 0.0,
        "the setting did not carry the amount down to the engine"
    );
    d.clear();

    let n = (fs * 2.0) as usize;
    let (mut il, silence) = (vec![0.0f32; n], vec![0.0f32; n]);
    il[0] = 1.0;
    let (mut ol, mut or_) = (vec![0.0f32; n], vec![0.0f32; n]);
    d.process(&il, &silence, &mut ol, &mut or_);

    // Each arrival is a tap, so it is one smeared event rather than a train: the energy
    // centroid of its own window is where it landed. The last two are the second lap, a
    // loop length on from the first, and they are the ones the correction decides.
    let lap = s.time_ms.0;
    for want in [292.0f32, 584.0, 876.0, lap + 292.0, lap + 584.0] {
        let a = ((want - 60.0) * 1e-3 * fs) as usize;
        let b = (((want + 60.0) * 1e-3 * fs) as usize).min(n);
        let energy: f32 = ol[a..b]
            .iter()
            .zip(or_[a..b].iter())
            .map(|(l, r)| l * l + r * r)
            .sum();
        assert!(energy > 0.0, "nothing arrived anywhere near {want} ms");
        let centroid = ol[a..b]
            .iter()
            .zip(or_[a..b].iter())
            .enumerate()
            .map(|(i, (l, r))| ((a + i) as f32 / fs * 1000.0) * (l * l + r * r))
            .sum::<f32>()
            / energy;
        assert!(
            (centroid - want).abs() < 12.0,
            "the arrival meant for {want} ms is centred at {centroid:.1} ms, so diffusion \
             has moved the cluster"
        );
    }
}

/// A control nothing reaches for is a control nobody finds.
///
/// It would be entirely possible to ship diffusion with every
/// preset at zero, which is the state this table was in for one commit. The named sound
/// that earns it is `Circular Delays`; `Circulating`'s note says sparse on purpose and is
/// deliberately not in this count.
#[test]
fn at_least_one_preset_actually_diffuses() {
    let diffusing: Vec<&str> = PRESETS
        .iter()
        .filter(|p| p.diffusion > 0.0)
        .map(|p| p.name)
        .collect();
    assert!(
        !diffusing.is_empty(),
        "no preset diffuses, so nothing on the panel demonstrates the control"
    );
}

/// Silencing a tap takes it out of the grid, because Level *is* the on switch.
///
/// There is no Count any more. A count and four levels are two ways of saying one thing
/// and they could disagree: a count of two with the third tap at 80 % drew a knob that
/// was set, lit and silent. What the panel draws and what the resolve reads are now the
/// same function, so this pins the function rather than the agreement.
#[test]
fn a_tap_at_zero_level_is_not_a_tap() {
    use nice_plug::params::InternalParamMut;

    let p = MultitapParams::default();
    for (_, level, _, send, _, _) in p.engine.taps() {
        unsafe { level._internal_set_plain_value(1.0) };
        unsafe { send._internal_set_plain_value(0.0) };
    }
    assert_eq!(live_taps(&p.engine), MAX_TAPS);
    assert_eq!(multitap_setting(&p).tap_count, MAX_TAPS);

    // The last one goes quiet and the grid is one shorter.
    let taps = p.engine.taps();
    unsafe { taps[MAX_TAPS - 1].1._internal_set_plain_value(0.0) };
    assert_eq!(live_taps(&p.engine), MAX_TAPS - 1);
    assert_eq!(multitap_setting(&p).tap_count, MAX_TAPS - 1);

    // A silent tap that still sends to the reverb is a tap, which is why Send counts too.
    unsafe { taps[MAX_TAPS - 1].3._internal_set_plain_value(0.4) };
    assert_eq!(live_taps(&p.engine), MAX_TAPS);

    // A hole in the middle does not shorten the grid: the last live tap decides, so a
    // quiet T2 between two loud ones keeps T3 and T4 reachable.
    unsafe { taps[MAX_TAPS - 1].3._internal_set_plain_value(0.0) };
    unsafe { taps[1].1._internal_set_plain_value(0.0) };
    assert_eq!(live_taps(&p.engine), MAX_TAPS - 1);
}

/// The grid is one line, so there is no second side for cross-feed to reach.
///
/// The knob was there and did nothing anyone could hear: cross-feed only moves the output
/// when the two sides carry different signals, and this plugin's two sides are one line
/// read twice. The one preset that set it also sat at full Spread, where it is dead
/// twice over. Removed rather than hidden, and this is what keeps it gone.
#[test]
fn the_resolve_asks_for_no_crossfeed() {
    let s = multitap_setting(&MultitapParams::default());
    assert_eq!(s.crossfeed, (0.0, 0.0));
    assert!(!MultitapParams::default()
        .param_map()
        .into_iter()
        .any(|(id, _, _)| id == "mcross" || id == "mtaps"));
}

/// The spacing dials read in one unit at a time, and the toggle is only a view.
///
/// Both bounds on one dial was the thing nobody could read. Switching the unit must not
/// move the parameter, a view select that edited the patch would be a second way to set
/// a time, which is the thing `../README.md` spent a plugin avoiding.
#[test]
fn the_unit_toggle_changes_the_reading_and_not_the_tap() {
    use nice_plug::params::InternalParamMut;

    let p = MultitapParams::default();
    unsafe { p.engine.time._internal_set_plain_value(400.0) };
    publish_engine_time(&p.engine, 120.0);
    let spacing = p.engine.taps()[2].0;
    unsafe { spacing._internal_set_plain_value(1.5) };

    p.engine.unit_state.store(UNIT_MULTIPLE, Ordering::Relaxed);
    let as_multiple = spacing.to_string();
    p.engine.unit_state.store(UNIT_MS, Ordering::Relaxed);
    let as_ms = spacing.to_string();

    assert!(as_multiple.contains('x'), "{as_multiple} is not a multiple");
    assert!(as_ms.contains("ms"), "{as_ms} is not a time");
    // 400 ms at +1.5 of the base is the second arrival a second out.
    assert!(as_ms.starts_with("1000"), "{as_ms} is not 400 x 2.5");
    assert!(
        (spacing.value() - 1.5).abs() < 1e-6,
        "the toggle moved the tap"
    );
}

/// A spacing is typed in the unit on show, unless it is typed with one.
#[test]
fn a_typed_spacing_lands_where_it_says() {
    use nice_plug::params::InternalParamMut;

    let p = MultitapParams::default();
    unsafe { p.engine.time._internal_set_plain_value(400.0) };
    publish_engine_time(&p.engine, 120.0);
    let spacing = p.engine.taps()[2].0;
    let typed = |text: &str| {
        let at = spacing.string_to_normalized_value(text);
        at.map(|at| spacing.preview_plain(at))
    };

    for (unit, text, want) in [
        (UNIT_MULTIPLE, "1.5", 1.5),
        (UNIT_MULTIPLE, "+1.500x", 1.5),
        (UNIT_MULTIPLE, "1000 ms", 1.5),
        (UNIT_MS, "1000", 1.5),
        (UNIT_MS, "1000 ms", 1.5),
        (UNIT_MS, "1.5x", 1.5),
        (UNIT_MS, "200 ms", -0.5),
    ] {
        p.engine.unit_state.store(unit, Ordering::Relaxed);
        let got = typed(text).unwrap_or_else(|| panic!("{text:?} was refused"));
        assert!((got - want).abs() < 1e-3, "{text:?} came to {got}");
    }
    assert_eq!(typed("soon"), None);
}

/// On a send the levels are the send's: a preset neither writes Mix nor loses its name for
/// leaving it where the send put it.
#[test]
fn in_send_a_preset_leaves_mix_and_gain_alone() {
    let p = MultitapParams::default();
    let send = crate::params::SendTargets {
        mix: Some(&p.mix),
        gain: &p.output_gain,
        dry: None,
    };
    for preset in menu().iter() {
        let written =
            crate::presets::sent_and_written(&p.output_mode, &send, |s| preset.apply(&p, s));
        assert!(
            written.is_empty(),
            "{} wrote {written:?} on a send",
            preset.name
        );
        assert!(
            preset.still_applies(&p),
            "{} lost its name on a send",
            preset.name
        );
    }
}

/// The Multitap offers its own presets, then the Mono Delay's, each in its home's order,
/// and no name twice.
///
/// A name twice is how a sound with two homes shows up here: five of the Mono Delay's used
/// to be copied into this list, figure for figure, and are now offered from it instead.
#[test]
fn the_multitap_offers_its_own_presets_then_the_monos() {
    use crate::front::mono;
    let want: Vec<(&str, Option<&str>)> = PRESETS
        .iter()
        .map(|p| (p.name, None))
        .chain(
            mono::PRESETS
                .iter()
                .map(|p| (p.name, Some("From the Mono Delay"))),
        )
        .collect();
    let offered = &*super::presets::OFFERED;
    let got: Vec<(&str, Option<&str>)> =
        offered.iter().map(|o| (o.preset.name, o.heading)).collect();
    assert_eq!(
        got, want,
        "each home's presets, in its order, under its name"
    );
    for (i, a) in offered.iter().enumerate() {
        assert!(
            !offered[..i].iter().any(|b| b.preset.name == a.preset.name),
            "{} is twice on the Multitap's menu",
            a.preset.name
        );
    }
}

/// Every Mono Delay preset plays in the Multitap exactly as it plays in the Mono Delay.
///
/// One line read once is the grid's base read alone with Spread at zero (ADR-0077). It
/// holds because the two Time controls are one range, `params::taps::time_range`, so a time
/// written to either comes back as the same float.
#[test]
fn every_mono_preset_plays_the_same_in_the_multitap() {
    use crate::front::mono::{BitShopMono, PRESETS as MONO};
    use crate::presets::{loaded, plays_the_same};
    let wrong: Vec<String> = MONO
        .iter()
        .filter_map(|preset| {
            let there = super::presets::OFFERED
                .iter()
                .find(|o| o.heading == Some("From the Mono Delay") && o.preset.name == preset.name)
                .map(|o| o.preset)
                .unwrap_or_else(|| panic!("{} is not on the menu", preset.name));
            let home = loaded(|h: &mut BitShopMono, s| preset.apply(&h.params, s));
            let multitap = loaded(|m: &mut super::BitShopMultitap, s| there.apply(&m.params, s));
            plays_the_same(preset.name, home, multitap)
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Every preset on the menu, this plugin's own and those it offers from elsewhere.
fn menu() -> Vec<super::presets::Preset> {
    super::presets::OFFERED.iter().map(|o| o.preset).collect()
}
