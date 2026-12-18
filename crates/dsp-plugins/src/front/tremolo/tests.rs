//! What this front end claims, made checkable.
//!
//! The chain is short enough to run here rather than in `dsp-measure`: there is no network
//! to fill and no tail to wait for, so a second of tone is a whole measurement. Anything
//! that wants a figure quoted still belongs in `--bin trem`; what is here is the set of
//! claims the panel and its comments make.

use nice_plug::params::InternalParamMut;

use nice_plug::prelude::*;

use super::params::*;
use super::*;
use crate::editor::{gain_trace, SCOPE_POINTS, TREM_SCOPE_CYCLES};
use crate::presets::Recorder;
use dsp_core::controls::character::Flavour;
use dsp_core::effects::tremolo::DEFAULT_CROSSOVER_HZ;
use dsp_core::{Character, OnePoleLp, Tremolo, TremoloSetting};

const SR: f32 = 48_000.0;
const BLOCK: usize = 64;

/// A tone, long enough to hold several cycles of the slowest preset worth testing.
///
/// Loud on purpose. Every stage in a `Character` block is normalised to pass a quiet
/// signal unchanged, so how much a medium does, and how far apart two of them measure, is a
/// fact about the level reaching them as much as about the drive. At a peak of 0.2
/// the transistor amplifier is within 0.004 of a wire, which would make
/// `every_medium_measures_apart_from_the_others_without_a_line` a test of the test
/// signal. `--bin trem` has the table across three levels.
fn tone(len: usize) -> Vec<f32> {
    (0..len)
        .map(|k| 0.8 * (k as f32 * 220.0 * std::f32::consts::TAU / SR).sin())
        .collect()
}

/// The front end's own chain, run off a setting rather than off a host.
///
/// Deliberately the same three steps `process` takes, in the same order, written once
/// here: a test that assembled a different chain would be measuring a plugin that does
/// not ship. The smoothers are not run, a preset's mix is a constant, and the ramp is
/// `nice_plug`'s business rather than this chain's.
fn run(s: &CycleSetting, mix: f32, len: usize) -> (Vec<f32>, Vec<f32>) {
    run_on(s, mix, &tone(len))
}

/// The same chain, over a signal the caller chooses.
fn run_on(s: &CycleSetting, mix: f32, dry: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let len = dry.len();
    let mut trem = Tremolo::new(SR);
    cycle::configure(&mut trem, s);
    let mut character = Character::with_sample_rate(SR);
    let settings = s.spine.apply_to_block(&mut character);
    let medium_hz = BASE_DAMPING_HZ * settings.damping_scale;
    let mut medium = [OnePoleLp::new(medium_hz, SR); 2];
    let medium_on = medium_hz < BASE_DAMPING_HZ;
    let amp_on = !character.is_bypassed();

    let (mut l, mut r) = (dry.to_vec(), dry.to_vec());
    for k in (0..len).step_by(BLOCK) {
        let n = BLOCK.min(len - k);
        trem.process_in_place(&mut l[k..k + n], &mut r[k..k + n]);
    }
    for k in 0..len {
        let (mut wl, mut wr) = (l[k], r[k]);
        if amp_on {
            wl = character.process(0, wl);
            wr = character.process(1, wr);
        }
        if medium_on {
            wl = medium[0].process(wl);
            wr = medium[1].process(wr);
        }
        l[k] = dry[k] * (1.0 - mix) + wl * mix;
        r[k] = dry[k] * (1.0 - mix) + wr * mix;
    }
    (l, r)
}

fn clean(depth: f32) -> CycleSetting {
    CycleSetting {
        trem: TremoloSetting {
            rate_hz: 5.0,
            depth,
            shape: 0.0,
            skew: 0.0,
            bias: 0.0,
            jitter: 0.0,
            stereo_turns: 0.0,
            band_turns: 0.0,
            crossover_hz: 800.0,
        },
        spine: Medium::Clean.spine(0.0),
    }
}

/// [`clean`] with some of its cycle changed.
fn cycled(depth: f32, set: impl FnOnce(&mut TremoloSetting)) -> CycleSetting {
    let mut s = clean(depth);
    set(&mut s.trem);
    s
}

/// Peak-to-trough swing of a signal's envelope, as a fraction of its peak.
fn pulse_depth(v: &[f32]) -> f32 {
    let w = (SR * 0.002) as usize;
    let env: Vec<f32> = v
        .chunks(w)
        .map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs())))
        .collect();
    let hi = env.iter().fold(0.0f32, |m, &x| m.max(x));
    let lo = env.iter().fold(f32::MAX, |m, &x| m.min(x));
    if hi <= 0.0 {
        0.0
    } else {
        (hi - lo) / hi
    }
}

/// Two tones, one each side of the default crossover, so the bands have something of
/// their own to carry. A single tone would sit almost entirely in one band, and a
/// harmonic tremolo with nothing in its high band is a plain one.
fn two_tones(n: usize) -> Vec<f32> {
    (0..n)
        .map(|k| {
            let t = k as f32 / SR;
            0.35 * (t * 150.0 * std::f32::consts::TAU).sin()
                + 0.35 * (t * 3_000.0 * std::f32::consts::TAU).sin()
        })
        .collect()
}

/// How far the level swings, as a fraction of its peak.
///
/// RMS over a window that is a whole number of cycles of both tones, 640 samples is two
/// of the 150 Hz and forty of the 3 kHz at this rate. A window that is not makes the low
/// tone's RMS ripple by a few per cent as its phase walks through, which is the same
/// order as the effect being looked for.
fn level_swing(v: &[f32]) -> f32 {
    let env: Vec<f32> = v[v.len() / 2..]
        .chunks(640)
        .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let hi = env.iter().fold(0.0f32, |m, &x| m.max(x));
    let lo = env.iter().fold(f32::MAX, |m, &x| m.min(x));
    if hi <= 0.0 {
        0.0
    } else {
        (hi - lo) / hi
    }
}

fn worst_difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()))
}

/// The front end carries its own parameters and none of the engine's.
///
/// ADR-0053's claim that a front end is a chain over the core rather than a view of
/// `Engine`, made checkable: a view would have brought the FDN's parameters with it
/// whether or not the panel drew them.
#[test]
fn the_tremolo_front_end_owns_only_what_it_uses() {
    let params = TremoloParams::default();
    let ids: Vec<String> = Params::param_map(&params)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();

    let mut expected = vec![
        "rate", "trsync", "trdiv", "depth", "phase", "bands", "xover", "shapeax", "skew", "bias",
        "jitter", "medium", "charact", "mix", "outgain",
    ];
    expected.sort_unstable();
    let mut got: Vec<&str> = ids.iter().map(String::as_str).collect();
    got.sort_unstable();
    assert_eq!(got, expected, "the tremolo front end's parameters");
}

/// Mix is Depth while the path is linear, to the last bit.
///
/// The blend is `dry(1-m) + dry*g*m`, which is `dry` times `(1-m) + g*m`, an affine map
/// of the gain, and the gain law is itself affine in the oscillator, so the composition is
/// the same law at depth `d*m`. Both channels take the same map, so a stereo offset does
/// not rescue it either: an auto-pan blended halfway is a shallower auto-pan and not a
/// narrower one.
///
/// This is why the panel is allowed to carry both, not why it has to. The next test is
/// that half.
#[test]
fn mix_is_exactly_depth_while_the_path_is_linear() {
    let len = (SR * 0.5) as usize;
    for (depth, mix) in [(1.0f32, 0.5f32), (0.8, 0.25), (0.6, 0.75), (0.4, 1.0)] {
        let (blended, _) = run(&clean(depth), mix, len);
        let (shallow, _) = run(&clean(depth * mix), 1.0, len);
        let worst = worst_difference(&blended, &shallow);
        assert!(
            worst < 1e-6,
            "depth {depth} at mix {mix} is not depth {}: worst {worst}",
            depth * mix
        );
    }
    // And with the sides in opposition, where the control is an auto-pan instead.
    let mut panned = clean(1.0);
    panned.trem.stereo_turns = 0.5;
    let (bl, br) = run(&panned, 0.5, len);
    let mut half = clean(0.5);
    half.trem.stereo_turns = 0.5;
    let (sl, sr) = run(&half, 1.0, len);
    assert!(worst_difference(&bl, &sl).max(worst_difference(&br, &sr)) < 1e-6);
}

/// The amplifier is what makes Mix a control of its own.
///
/// A saturator flattens the loud half of the cycle, so the wet path stops being a scaled
/// copy of the dry and blending it stops being a depth change. Checked against the
/// *closest* depth the blend could possibly be, so this cannot pass merely by the two
/// being at different levels.
#[test]
fn the_amplifier_is_what_makes_mix_a_control_of_its_own() {
    let len = (SR * 0.5) as usize;
    let driven = |depth: f32| CycleSetting {
        spine: Medium::Tube.spine(0.8),
        ..clean(depth)
    };
    let (blended, _) = run(&driven(1.0), 0.5, len);
    let mut closest = f32::MAX;
    for i in 0..=100 {
        let (shallow, _) = run(&driven(i as f32 / 100.0), 1.0, len);
        closest = closest.min(worst_difference(&blended, &shallow));
    }
    assert!(
        closest > 1e-3,
        "with the amplifier in the path a blend is still just a depth: {closest}"
    );
}

/// Clean at any character is a wire around the oscillator, bit for bit.
///
/// Clean is the absence of a medium rather than a medium of its own, so the knob beside it
/// has nothing to drive, which is why the panel greys it out, and why that is honest
/// rather than decorative.
#[test]
fn character_moves_a_medium_and_does_nothing_at_all_on_clean() {
    let len = (SR * 0.25) as usize;
    let at = |amount: f32| CycleSetting {
        spine: Medium::Clean.spine(amount),
        ..clean(0.7)
    };
    let (zero, _) = run(&at(0.0), 1.0, len);
    for amount in [0.25f32, 0.5, 1.0] {
        let (moved, _) = run(&at(amount), 1.0, len);
        assert_eq!(zero, moved, "Clean at {amount}");
    }
    // And a medium that is there does move, so this is not passing because the harness
    // ignores the spine.
    let (tube, _) = run(
        &CycleSetting {
            spine: Medium::Tube.spine(0.8),
            ..clean(0.7)
        },
        1.0,
        len,
    );
    assert!(worst_difference(&zero, &tube) > 1e-3);
}

/// Every medium still measures apart from the others with no delay line under it.
///
/// The reason this is a test and not a comment: a bucket brigade's clock coupling and its
/// register's wobble both live on the line, and there is no line here, so the Analog
/// flavour arrives with two of its four facts missing, and the question of whether what is
/// left is still a sound of its own is a measurement. `dsp-core`'s own
/// `no_two_flavours_sound_the_same_at_full_amount` makes the same check with a line under
/// it; this is the one that covers the panel actually shipped.
///
/// The claim names a level, and has to. A clipper with nothing to clip is a wire, which
/// is true of every saturator and is not a flavour collapsing, so this asks the question
/// at a level a player would actually send, which is what `tone` is loud for.
///
/// If this ever fails at that level, the honest fix is to stop offering the medium that
/// has collapsed into its neighbour, not to loosen the bound.
#[test]
fn every_medium_measures_apart_from_the_others_without_a_line() {
    let len = (SR * 0.25) as usize;
    let outputs: Vec<(Medium, Vec<f32>)> = MEDIA
        .iter()
        .map(|&m| {
            let (l, _) = run(
                &CycleSetting {
                    spine: m.spine(1.0),
                    ..clean(0.0)
                },
                1.0,
                len,
            );
            (m, l)
        })
        .collect();

    for (i, (a, left)) in outputs.iter().enumerate() {
        for (b, right) in &outputs[i + 1..] {
            let worst = worst_difference(left, right);
            assert!(
                worst > 1e-2,
                "{a:?} and {b:?} are the same medium without a line: worst {worst}"
            );
        }
    }
}

/// Every medium the panel offers reaches a core flavour, and Clean reaches none.
#[test]
fn the_panel_offers_every_flavour_the_core_has_and_one_that_is_not_one() {
    let reached: Vec<Flavour> = MEDIA.iter().filter_map(|m| m.to_core()).collect();
    for flavour in Flavour::ALL {
        assert!(
            reached.contains(&flavour),
            "{flavour:?} is not on the panel"
        );
    }
    assert_eq!(reached.len(), Flavour::ALL.len(), "a flavour twice over");
    assert_eq!(MEDIA.len(), Medium::variants().len(), "MEDIA is incomplete");
    assert_eq!(Medium::Clean.to_core(), None);
}

/// The picture is the gain the audio gets.
///
/// `gain_trace` walks the oscillator at the rate it draws at rather than at audio rate, so
/// what this checks is that the walk itself is the component's: a tremolo configured by
/// the same `configure` and run at that same rate gives the trace back, sample for sample.
/// `dsp-core`'s `a_copy_of_the_oscillator_through_the_gain_law_is_what_the_audio_gets`
/// carries the other half, that the walk is what `process_in_place` does.
#[test]
fn the_picture_is_the_gain_the_audio_gets() {
    let s = CycleSetting {
        trem: TremoloSetting {
            rate_hz: 3.0,
            depth: 0.8,
            shape: -0.4,
            skew: 0.3,
            bias: 0.2,
            jitter: 0.0,
            stereo_turns: 0.25,
            band_turns: 0.0,
            crossover_hz: 800.0,
        },
        spine: Medium::Clean.spine(0.0),
    };
    let trace = gain_trace(&s.trem);
    assert_eq!(trace.rows.len(), 2, "two sides, one band");

    let mut trem = Tremolo::new(SCOPE_POINTS as f32 * s.trem.rate_hz);
    cycle::configure(&mut trem, &s);
    for (k, (want_l, want_r)) in trace.rows[0].iter().zip(&trace.rows[1]).enumerate() {
        // One sample at a time, so each block's first sample is the one the oscillator is
        // read at, which is the point the trace records.
        let (mut l, mut r) = (vec![1.0f32], vec![1.0f32]);
        trem.process_in_place(&mut l, &mut r);
        assert_eq!((l[0], r[0]), (*want_l, *want_r), "point {k}");
    }
}

/// The picture draws as many curves as there are different gains, and no more.
///
/// Four reads exist and fewer are distinct. A curve drawn exactly under another says
/// there are two of something when there is one, which is the same mistake as a Depth
/// knob that changes only the numbers beside the box.
#[test]
fn the_picture_has_one_curve_per_gain_that_differs() {
    let cases = [
        (0.0f32, 0.0f32, 1usize),
        (0.25, 0.0, 2),
        (0.0, 0.5, 2),
        (0.25, 0.5, 4),
    ];
    for (stereo, band, want) in cases {
        let s = cycled(0.8, |c| {
            c.stereo_turns = stereo;
            c.band_turns = band;
        });
        assert_eq!(
            gain_trace(&s.trem).rows.len(),
            want,
            "stereo {stereo}, bands {band}"
        );
    }
}

/// A band offset of zero is the plain tremolo it was, through the front end's own chain.
///
/// `dsp-core` checks the component; this checks that the front end does not reach past it
/// and set a crossover that leaves a filter running. The Split knob is greyed out at this
/// setting for exactly this reason, and the greying is honest only if this holds.
#[test]
fn the_crossover_decides_nothing_while_there_is_one_band() {
    let len = (SR * 0.3) as usize;
    let (want, _) = run(&clean(0.9), 1.0, len);
    for crossover_hz in [100.0f32, 800.0, 3_000.0] {
        let (got, _) = run(
            &cycled(0.9, |c| {
                c.crossover_hz = crossover_hz;
            }),
            1.0,
            len,
        );
        assert_eq!(got, want, "crossover {crossover_hz}");
    }
}

/// The bands in opposition steady the level, through the chain the panel ships.
///
/// `dsp-core` measures the balance swinging; what matters here is the half a listener
/// notices first. That a harmonic tremolo at full depth does not pulse the way a plain
/// one does, which is why it is a different effect and not a deeper setting of this one.
#[test]
fn a_harmonic_tremolo_pulses_far_less_than_the_plain_one() {
    let input = two_tones((SR * 2.0) as usize);
    let at = |band_turns: f32| {
        let (l, _) = run_on(
            &cycled(1.0, |c| {
                c.rate_hz = 2.0;
                c.band_turns = band_turns;
            }),
            1.0,
            &input,
        );
        level_swing(&l)
    };
    let plain = at(0.0);
    let harmonic = at(0.5);
    assert!(
        plain > 0.9,
        "a plain tremolo at full depth should pulse: {plain}"
    );
    assert!(
        harmonic < plain * 0.5,
        "the bands did not steady the level: {harmonic} against {plain}"
    );
}

/// A silent control is a flat line, and the scope must still be able to draw it.
#[test]
fn zero_depth_is_a_flat_trace_at_unity() {
    let trace = gain_trace(&clean(0.0).trem);
    assert_eq!(trace.rows.len(), 1);
    assert!(trace.rows[0].iter().all(|&g| g == 1.0));
    assert_eq!(trace.mean, 1.0);
    assert_eq!(trace.rows[0].len(), SCOPE_POINTS * TREM_SCOPE_CYCLES + 1);
}

/// The reference line is where Depth and Bias put it, and nothing else moves it.
///
/// Written first as "the three shape controls move it", and the measurement said no: a
/// square costs exactly what a sine does, to six figures. Every shape on the axis is odd
/// about its zero crossings and the skew warp is odd about the same two points, so the
/// oscillator's average over a cycle is zero at any shape and any skew, and the gain law
/// is affine in it, so the average gain is `1 - depth/2` whatever those two are set to.
/// Bias is the one control that is *not* an odd operation, which is why it is the one that
/// moves the line.
///
/// Worth keeping as an exactness claim rather than deleting: it says the line is a reading
/// about Depth and Bias, and it is why the picture does not pretend Shape costs level.
#[test]
fn the_reference_line_is_where_depth_and_bias_put_it() {
    for depth in [0.25f32, 0.6, 1.0] {
        let want = 1.0 - depth * 0.5;
        for shape in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
            for skew in [-0.9f32, 0.0, 0.9] {
                let mean = gain_trace(
                    &cycled(depth, |c| {
                        c.shape = shape;
                        c.skew = skew;
                    })
                    .trem,
                )
                .mean;
                assert!(
                    (mean - want).abs() < 2e-3,
                    "depth {depth} shape {shape} skew {skew} cost {mean}, not {want}"
                );
            }
        }
    }

    // And bias, which is the control that does move it, in both directions.
    let flat = gain_trace(&clean(1.0).trem).mean;
    let open = gain_trace(
        &cycled(1.0, |c| {
            c.bias = 0.8;
        })
        .trem,
    )
    .mean;
    let shut = gain_trace(
        &cycled(1.0, |c| {
            c.bias = -0.8;
        })
        .trem,
    )
    .mean;
    assert!(
        open > flat + 0.05 && shut < flat - 0.05,
        "bias moved nothing: {open} {flat} {shut}"
    );
}

/// Every preset is still itself once applied, and no two are the same patch.
#[test]
fn every_preset_is_a_patch_of_its_own() {
    for (i, preset) in PRESETS.iter().enumerate() {
        for (j, other) in PRESETS.iter().enumerate() {
            if i != j {
                assert_ne!(preset.name, other.name, "two presets share a name");
            }
        }
        assert!(!preset.note.is_empty(), "{} has no note", preset.name);

        // Every figure a preset carries has to be one the control can hold, or loading it
        // would give a patch the picker then says is not loaded.
        let c = preset.cycle();
        assert!(
            (0.05..=20.0).contains(&c.trem.rate_hz),
            "{} rate {}",
            preset.name,
            c.trem.rate_hz
        );
        assert!((0.0..=1.0).contains(&c.trem.depth), "{} depth", preset.name);
        assert!(
            (-1.0..=1.0).contains(&c.trem.shape),
            "{} shape",
            preset.name
        );
        assert!((-1.0..=1.0).contains(&c.trem.skew), "{} skew", preset.name);
        assert!((-1.0..=1.0).contains(&c.trem.bias), "{} bias", preset.name);
        assert!(
            (0.0..=1.0).contains(&c.trem.jitter),
            "{} jitter",
            preset.name
        );
        assert!(
            (0.0..=0.5).contains(&c.trem.stereo_turns),
            "{} stereo {}",
            preset.name,
            c.trem.stereo_turns
        );
        assert!(
            (0.0..=0.5).contains(&c.trem.band_turns),
            "{} bands {}",
            preset.name,
            c.trem.band_turns
        );
        assert!(
            (100.0..=3_000.0).contains(&c.trem.crossover_hz),
            "{} split {}",
            preset.name,
            c.trem.crossover_hz
        );
        assert!(
            (0.0..=1.0).contains(&preset.mix),
            "{} mix {}",
            preset.name,
            preset.mix
        );
        // A character setting on Clean would be a preset asking for a knob the panel has
        // greyed out.
        if preset.medium == Medium::Clean {
            assert_eq!(preset.character, 0.0, "{} drives nothing", preset.name);
        } else {
            assert!(
                preset.character > 0.0,
                "{} chose a medium and left it off",
                preset.name
            );
        }
    }
}

/// Every preset moves the signal, and the ones that claim an effect reach it.
///
/// Weak as a check on taste, which is not checkable; strong as a check that a preset was
/// not left half-edited, which has happened in this project before.
#[test]
fn every_preset_pulses_and_the_panner_pans() {
    let len = (SR * 3.0) as usize;
    for preset in PRESETS {
        let (l, r) = run(&preset.cycle(), preset.mix, len);
        let depth = pulse_depth(&l);
        assert!(depth > 0.05, "{} does not pulse: {depth}", preset.name);
        if preset.cycle().trem.stereo_turns >= 0.5 {
            // In opposition the two sides are at their loudest at different times, so
            // neither envelope is the other's.
            assert!(
                worst_difference(&l, &r) > 0.05,
                "{} claims to pan and does not",
                preset.name
            );
        }
    }
}

/// The scope lines up with the row of sections above it.
///
/// The LFO panel is as wide as its knobs and picture, and the row above it is as wide as three
/// sections of knobs; nothing makes those agree except choosing [`SCOPE_WIDTH`] so they
/// do. Ragged panel edges read as a mistake, and `every_section_panel_is_the_same_width`
/// exists for the same reason, one tier up.
///
/// Measured rather than modelled. `editor::section`'s own comment is the warning: hand
/// adding the widths of a row's knobs and gaps "is a sum that was wrong by 92 points the
/// first time and would go wrong again on the next edit". So the test lays the real panel
/// out and compares what the sections actually came to.
#[test]
fn the_scope_is_as_wide_as_the_row_of_sections_above_it() {
    crate::editor::clear_panel_widths();
    // Room enough that nothing wraps for want of space: a panel laid out in a window too
    // small reports the size it was squeezed into rather than the one it wants.
    let (_ctx, out, _) = crate::headless::FrontEnd::Tremolo.frame((2400.0, 1600.0));
    let mut textures = out.textures_delta;
    textures.clear();

    let panels = crate::editor::panel_widths();
    let width = |name: &str| {
        panels
            .iter()
            .find(|p| p.title == name)
            .unwrap_or_else(|| panic!("no {name} panel was laid out, in {panels:?}"))
            .width
    };

    let row = ["Bands", "Medium", "Output"];
    let total: f32 = row.iter().map(|name| width(name)).sum::<f32>()
        + crate::editor::PANEL_GAP * (row.len() - 1) as f32;
    let shape = width(crate::editor::LFO);
    assert!(
        (shape - total).abs() < 1.0,
        "the LFO panel is {shape} wide and the row above it is {total}: \
         move SCOPE_WIDTH by {}",
        total - shape
    );
}

/// A preset states its rate in hertz, so loading one takes the Rate knob back from Sync.
///
/// Left on, `TempoDivision` decides the rate and the preset's own figure reaches nothing,
/// while `knob_switched` draws the division in that cell, so the control holding the
/// figure is not even on the panel to disagree with. A patch that loaded that way would be
/// a speed nobody wrote, under a name that claims one.
///
/// This calls the real `apply` through [`Recorder`] rather than re-declaring its writes,
/// which is the point: the gap this closes was in the list `apply` keeps, and a test that
/// kept its own copy of that list would have passed throughout.
#[test]
fn every_preset_takes_the_rate_knob_back_from_sync() {
    for preset in PRESETS {
        let p = TremoloParams::default();
        // Safe: there is no host here, so there is nothing to tell that a parameter moved.
        unsafe { p.tremolo.sync._internal_set_plain_value(true) };

        let recorder = Recorder::default();
        preset.apply(&p, &ParamSetter::new(&recorder));

        assert!(
            recorder.wrote("Trem Sync"),
            "{} leaves Sync wherever it found it",
            preset.name
        );
        assert!(!p.tremolo.sync.value(), "{} loads synced", preset.name);
        assert!(
            preset.still_applies(&p),
            "{} does not read back as itself",
            preset.name
        );

        // And the name goes the moment the division takes the rate back, because from
        // there on the patch is not this preset however the Rate knob reads.
        unsafe { p.tremolo.sync._internal_set_plain_value(true) };
        assert!(
            !preset.still_applies(&p),
            "{} still claims a synced patch",
            preset.name
        );
    }
}

/// Every control is either a preset's business or declared not to be.
///
/// Walks `param_map` rather than a list written here, so a control added later is a
/// failing test until someone says which it is (ADR-0018). The two exemptions are the ones
/// that are not the patch: Out Gain is the track's level, and Trem Div is read only by a
/// synced patch, which the test above establishes no preset here loads.
///
/// The failure this guards is a preset writing a control the panel does not draw, a
/// setting nobody could get back to by hand, and nothing would say it had moved.
#[test]
fn every_control_is_either_a_presets_business_or_declared_exempt() {
    const EXEMPT: [&str; 2] = ["Out Gain", "Trem Div"];

    let p = TremoloParams::default();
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

/// Split is the tremolo's other greyed knob, and a preset may not move it unseen.
///
/// With Bands at zero there is one band, the crossover decides nothing and the panel greys
/// the knob. A preset landing there may still write it, every one of them does, but only
/// to the figure the knob already holds, so nothing changes behind the grey. The sibling
/// claim for Character is in `every_preset_is_a_patch_of_its_own`.
#[test]
fn a_preset_that_greys_the_split_knob_leaves_it_where_it_was() {
    for preset in PRESETS {
        if preset.bands == 0.0 {
            assert_eq!(
                preset.crossover_hz, DEFAULT_CROSSOVER_HZ,
                "{} moves Split with the knob greyed",
                preset.name
            );
        }
    }
}
