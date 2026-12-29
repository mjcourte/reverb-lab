//! Claims about the suite as a set, which no one front end owns.

use super::*;

/// No two plugins this crate exports may share an identity.
///
/// Suite-wide, so it lives here rather than in any one front end's module: the claim is
/// about the set, and a test owned by one member would have to be found and extended by
/// whoever adds the next. **Every front end added to the suite belongs in the lists
/// below**, and the count is asserted so that exporting one without listing it fails
/// here rather than passing vacuously.
///
/// A collision is the one part of a split a host will not forgive: a project saves the
/// class ID, so the wrong plugin loads into a session that was mixed with the other.
/// `nice_export_clap!` refuses duplicate CLAP IDs itself; nothing checks the class IDs.
///
/// It asserts on `VST3_CLASS_ID` rather than the `PLATFORM_VST3_CLASS_ID` a host sees,
/// which is sound because the platform form is the same bytes permuted within the
/// GUID's fields, and a permutation is injective. Searching a built bundle for one of
/// these as text finds nothing for that same reason, which is not a sign the plugin is
/// missing, the factory carries the names.
#[test]
fn every_exported_plugin_has_an_identity_of_its_own() {
    use crate::front::cascade::BitShopCascade;
    use crate::front::character::BitShopCharacter;
    use crate::front::delay::BitShopDelay;
    use crate::front::flutter::BitShopFlutter;
    use crate::front::mega::BitShopMega;
    use crate::front::micropitch::BitShopMicropitch;
    use crate::front::modulation::BitShopModulation;
    use crate::front::mono::BitShopMono;
    use crate::front::multitap::BitShopMultitap;
    use crate::front::phaser::BitShopPhaser;
    use crate::front::reverb::BitShopReverb;
    use crate::front::ring::BitShopRing;
    use crate::front::settle::BitShopSettle;
    use crate::front::spring::BitShopSpring;
    use crate::front::tremolo::BitShopTremolo;
    use crate::front::voicing::BitShopVoicing;

    let clap_ids = [
        <BitShopLab as ClapPlugin>::CLAP_ID,
        <BitShopDelay as ClapPlugin>::CLAP_ID,
        <BitShopFlutter as ClapPlugin>::CLAP_ID,
        <BitShopTremolo as ClapPlugin>::CLAP_ID,
        <BitShopMicropitch as ClapPlugin>::CLAP_ID,
        <BitShopMega as ClapPlugin>::CLAP_ID,
        <BitShopMono as ClapPlugin>::CLAP_ID,
        <BitShopMultitap as ClapPlugin>::CLAP_ID,
        <BitShopReverb as ClapPlugin>::CLAP_ID,
        <BitShopModulation as ClapPlugin>::CLAP_ID,
        <BitShopPhaser as ClapPlugin>::CLAP_ID,
        <BitShopSpring as ClapPlugin>::CLAP_ID,
        <BitShopRing as ClapPlugin>::CLAP_ID,
        <BitShopSettle as ClapPlugin>::CLAP_ID,
        <BitShopVoicing as ClapPlugin>::CLAP_ID,
        <BitShopCascade as ClapPlugin>::CLAP_ID,
        <BitShopCharacter as ClapPlugin>::CLAP_ID,
    ];
    let class_ids = [
        <BitShopLab as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopDelay as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopFlutter as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopTremolo as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopMicropitch as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopMega as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopMono as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopMultitap as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopReverb as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopModulation as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopPhaser as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopSpring as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopRing as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopSettle as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopVoicing as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopCascade as Vst3Plugin>::VST3_CLASS_ID,
        <BitShopCharacter as Vst3Plugin>::VST3_CLASS_ID,
    ];
    let names = [
        <BitShopLab as Plugin>::NAME,
        <BitShopDelay as Plugin>::NAME,
        <BitShopFlutter as Plugin>::NAME,
        <BitShopTremolo as Plugin>::NAME,
        <BitShopMicropitch as Plugin>::NAME,
        <BitShopMega as Plugin>::NAME,
        <BitShopMono as Plugin>::NAME,
        <BitShopMultitap as Plugin>::NAME,
        <BitShopReverb as Plugin>::NAME,
        <BitShopModulation as Plugin>::NAME,
        <BitShopPhaser as Plugin>::NAME,
        <BitShopSpring as Plugin>::NAME,
        <BitShopRing as Plugin>::NAME,
        <BitShopSettle as Plugin>::NAME,
        <BitShopVoicing as Plugin>::NAME,
        <BitShopCascade as Plugin>::NAME,
        <BitShopCharacter as Plugin>::NAME,
    ];
    // This once guarded shrinkage only, against a hardcoded count, and said that
    // nothing could notice a front end exported but missing from these lists because
    // the macro exposes no list to compare against. True of the macro, false of the
    // crate: `FrontEnd::ALL` is that list, since a front end has to be in it to be
    // drawn, rendered, or scanned for glyphs. The spring is why this changed: it was
    // written, tested and documented, then left out of `nice_export_clap!`, and the
    // whole suite passed, because the one place that counts plugins was counting a
    // literal.
    assert_eq!(
        clap_ids.len(),
        crate::headless::FrontEnd::ALL.len(),
        "a front end is exported but unchecked here, or stopped being checked"
    );

    for i in 0..clap_ids.len() {
        for j in (i + 1)..clap_ids.len() {
            assert_ne!(clap_ids[i], clap_ids[j], "two front ends share a CLAP id");
            assert_ne!(
                class_ids[i], class_ids[j],
                "{} and {} share a VST3 class id, so one loads in place of the other",
                names[i], names[j]
            );
            assert_ne!(names[i], names[j], "two front ends share a name");
        }
    }
}

/// `$check` for each front end, as an array of functions.
///
/// The count is asserted against `FrontEnd::ALL`, so a front end exported and left out here
/// fails rather than going unchecked.
macro_rules! for_every_front_end {
    ($check:ident) => {{
        let checks = [
            $check::<BitShopLab>,
            $check::<crate::front::delay::BitShopDelay>,
            $check::<crate::front::flutter::BitShopFlutter>,
            $check::<crate::front::tremolo::BitShopTremolo>,
            $check::<crate::front::micropitch::BitShopMicropitch>,
            $check::<crate::front::mega::BitShopMega>,
            $check::<crate::front::mono::BitShopMono>,
            $check::<crate::front::multitap::BitShopMultitap>,
            $check::<crate::front::reverb::BitShopReverb>,
            $check::<crate::front::modulation::BitShopModulation>,
            $check::<crate::front::phaser::BitShopPhaser>,
            $check::<crate::front::spring::BitShopSpring>,
            $check::<crate::front::ring::BitShopRing>,
            $check::<crate::front::settle::BitShopSettle>,
            $check::<crate::front::voicing::BitShopVoicing>,
            $check::<crate::front::cascade::BitShopCascade>,
            $check::<crate::front::character::BitShopCharacter>,
        ];
        assert_eq!(
            checks.len(),
            crate::headless::FrontEnd::ALL.len(),
            "a front end is exported but not checked here"
        );
        checks
    }};
}

/// Play `P` with every parameter moving, and name the first block that called the allocator.
fn first_allocating_block<P: Plugin + Default>() -> Option<String> {
    const MAX_BLOCK: usize = 512;
    const BLOCKS: usize = 128;
    // Hosts do send short and ragged blocks, and a path that sizes something off the
    // block length is where an allocation hides.
    const SIZES: [usize; 4] = [MAX_BLOCK, 1, 64, 333];

    let mut rig = crate::headless::Rig::<P>::new(48_000.0, MAX_BLOCK);
    let (mut left, mut right) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
    let mut seed = 0x9e37_79b9u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    for block in 0..BLOCKS {
        // Outside the measured call, where the host's own wrapper does it. That walks the
        // states presets reach and more, including a line count or a mode changing under a
        // running block.
        if block % 4 == 3 {
            rig.move_every_parameter(&mut next);
        }
        let n = SIZES[block % SIZES.len()];
        for (l, r) in left[..n].iter_mut().zip(&mut right[..n]) {
            *l = next() - 0.5;
            *r = next() - 0.5;
        }
        let ((), calls) = crate::alloc_guard::allocations_during(|| {
            rig.process(&left[..n], &right[..n]);
        });
        if calls > 0 {
            return Some(format!(
                "{}: block {block}, {n} samples, called the allocator {calls} times",
                P::NAME
            ));
        }
    }
    None
}

/// No front end calls the allocator inside its own `process`, with every parameter moving.
///
/// The rule is the first one in `dsp-core/src/lib.rs`, and it binds the plugin's half as
/// much as the core's: an allocation on the audio thread can take a lock, and a lock is
/// a dropout. This drives the real `Plugin::process` of every front end through a stub
/// host, which the tests beside each front end cannot, since they reach the core or
/// `engine::EngineState::render` without a context.
#[test]
fn no_front_end_allocates_inside_process() {
    let failures: Vec<String> = for_every_front_end!(first_allocating_block)
        .iter()
        .filter_map(|check| check())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Play `P` with every parameter moving, and name the latency it reported if it is not zero.
fn latency_reported_by<P: Plugin + Default>() -> Option<String> {
    const MAX_BLOCK: usize = 512;
    const BLOCKS: usize = 32;

    let mut rig = crate::headless::Rig::<P>::new(48_000.0, MAX_BLOCK);
    if rig.reported_latency() != 0 {
        return Some(format!(
            "{}: reported {} samples from `activate`",
            P::NAME,
            rig.reported_latency()
        ));
    }

    let (mut left, mut right) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
    let mut seed = 0x9e37_79b9u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    for block in 0..BLOCKS {
        // A stage with latency usually has it only at some settings, so the parameters
        // move, as they do in the allocation test above and for the same reason.
        rig.move_every_parameter(&mut next);
        for (l, r) in left.iter_mut().zip(&mut right) {
            *l = next() - 0.5;
            *r = next() - 0.5;
        }
        rig.process(&left, &right);
        if rig.reported_latency() != 0 {
            return Some(format!(
                "{}: reported {} samples at block {block}",
                P::NAME,
                rig.reported_latency()
            ));
        }
    }
    None
}

/// Every front end reports zero latency, which is the figure a host should compensate by.
///
/// Zero is not a choice, it is what the chain is. The dry path is the raw input, copied
/// and blended against the wet without ever being delayed; the limiter has no lookahead
/// and says so; the ring modulator is deliberately not oversampled; and the Mega's
/// block-delayed feedback share is feedback rather than a delayed output. Nothing here
/// buffers the signal on its way through.
///
/// `nice-plug` starts its own figure at zero and reports it over both APIs, so a front end
/// that never calls `set_latency_samples` is already telling a host the truth. This is what
/// makes that a claim rather than a coincidence: **a stage with lookahead, an FFT or
/// oversampling breaks it**, and whoever adds one has to report the figure here rather
/// than leave every host compensating by nothing.
#[test]
fn every_front_end_reports_the_latency_it_has() {
    let reported: Vec<String> = for_every_front_end!(latency_reported_by)
        .iter()
        .filter_map(|check| check())
        .collect();
    assert!(reported.is_empty(), "{}", reported.join("\n"));
}

/// Panic inside `P`, and name whichever part of the containment did not hold.
fn containment_gap<P: crate::containment::Contained + Default>() -> Option<String> {
    let input = [0.25f32; 64];
    let mut rig = crate::headless::Rig::<P>::new(48_000.0, input.len());
    rig.process(&input, &input);

    let gap = |what: &str| Some(format!("{}: {what}", P::NAME));
    rig.fail_next_block();
    if !rig.fails_silent(&input, &input) {
        return gap("the block that panicked was not an error and silence");
    }
    let (silent, calls) =
        crate::alloc_guard::allocations_during(|| rig.fails_silent(&input, &input));
    if !silent {
        return gap("it played on from the state the panic abandoned");
    }
    if calls > 0 {
        return gap("staying silent called the allocator");
    }
    rig.activate();
    if rig.fails_silent(&input, &input) {
        return gap("activating it again did not bring it back");
    }
    None
}

/// A panic in any front end silences that front end until it is activated again.
///
/// Uncaught, it would reach the host's C call and abort the DAW. The panic is raised inside
/// `containment::contain`, so a front end whose `process` goes round it never panics here
/// and is named for playing on.
#[test]
fn a_panic_in_any_front_end_is_contained() {
    let gaps: Vec<String> = for_every_front_end!(containment_gap)
        .iter()
        .filter_map(|check| check())
        .collect();
    assert!(gaps.is_empty(), "{}", gaps.join("\n"));
}

mod export_tests {
    /// Both export macros name every front end, once each.
    ///
    /// The test above this one hand-writes the list it checks, so it cannot see the macro
    /// at all, and the macro is where the failure lives. It shipped twice. The spring was
    /// written, tested and documented and left out of `nice_export_clap!`; then the Mega
    /// was listed **twice** in the CLAP list and left out of the VST3 one entirely, so it
    /// had no VST3 at all while every test passed, including the one whose comment says it
    /// exists to stop exactly this.
    ///
    /// The only thing that sees a macro invocation is its text, so this reads the source.
    /// Unusual, and the alternative is another hand-written list, which is the thing that
    /// has now failed twice for the same reason.
    #[test]
    fn both_export_macros_name_every_front_end_exactly_once() {
        let src = include_str!("lib.rs");

        let list = |macro_name: &str| -> Vec<String> {
            let start = src
                .find(&format!("{macro_name}!("))
                .unwrap_or_else(|| panic!("{macro_name} is not invoked"));
            let body = &src[start + macro_name.len() + 2..];
            let end = body.find(");").expect("the invocation is not closed");
            body[..end]
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        };

        let clap = list("nice_export_clap");
        let vst3 = list("nice_export_vst3");
        let want = crate::headless::FrontEnd::ALL.len();
        for (which, got) in [("CLAP", &clap), ("VST3", &vst3)] {
            assert_eq!(
                got.len(),
                want,
                "{which} exports {} plugins, not {want}: {got:?}",
                got.len()
            );
            for (i, a) in got.iter().enumerate() {
                assert!(
                    !got[..i].contains(a),
                    "{which} exports {a} twice, so the host sees one plugin at two places"
                );
            }
        }
        assert_eq!(
            clap, vst3,
            "the two formats export different plugins, so one of them is missing a front end"
        );
    }
}

/// What a host may do to a front end between two blocks and what it feeds the next one.
#[derive(Clone, Copy, Debug)]
enum Abuse {
    /// Every parameter at one end of its range or the other, jumping between them.
    Corners,
    /// The tempo jumping, to values no musician would choose and some that are not numbers.
    Tempo,
    /// Samples that are not finite, or far past full scale.
    Samples,
}

/// Play `P` under `abuse` at every rate, and name each rate at which it did not survive.
fn breaks_under<P: crate::containment::Contained + Default>(abuse: Abuse) -> Vec<String> {
    const MAX_BLOCK: usize = 256;
    const BLOCKS: usize = 96;
    const SIZES: [usize; 4] = [MAX_BLOCK, 1, 64, 77];
    const TEMPI: [Option<f64>; 9] = [
        Some(120.0),
        Some(0.0),
        Some(999.0),
        None,
        Some(1e-9),
        Some(-60.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
        Some(1e300),
    ];
    const SAMPLES: [f32; 6] = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        1e-40,
        1e6,
    ];

    let mut broke = Vec::new();
    for rate in [8_000.0, 32_000.0, 44_100.0, 192_000.0, 384_000.0] {
        let mut rig = crate::headless::Rig::<P>::new(rate, MAX_BLOCK);
        let mut seed = 0x9e37_79b9u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let (mut left, mut right) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
        for block in 0..BLOCKS {
            if block % 3 == 1 {
                match abuse {
                    Abuse::Corners => rig.move_every_parameter(|| next().round()),
                    Abuse::Tempo | Abuse::Samples => rig.move_every_parameter(&mut next),
                }
            }
            if matches!(abuse, Abuse::Tempo) {
                rig.set_tempo(TEMPI[block % TEMPI.len()]);
            }
            let n = SIZES[block % SIZES.len()];
            for x in left[..n].iter_mut().chain(&mut right[..n]) {
                *x = next() - 0.5;
            }
            if matches!(abuse, Abuse::Samples) {
                left[n / 2] = SAMPLES[block % SAMPLES.len()];
                right[n / 3] = SAMPLES[block / 2 % SAMPLES.len()];
            }
            // Output that is not finite comes back as an error too, and past full scale it is
            // arithmetic overflowing rather than a defect.
            let failed = rig.fails_silent(&left[..n], &right[..n]);
            if rig.panicked() || (failed && !matches!(abuse, Abuse::Samples)) {
                let how = if rig.panicked() {
                    "panicked"
                } else {
                    "was not finite"
                };
                broke.push(format!("{} at {rate} Hz: block {block} {how}", P::NAME));
                break;
            }
        }
    }
    broke
}

fn assert_survives(abuse: Abuse) {
    let broke: Vec<String> = for_every_front_end!(breaks_under)
        .iter()
        .flat_map(|check| check(abuse))
        .collect();
    assert!(broke.is_empty(), "{}", broke.join("\n"));
}

/// Slice indexing is the panic no lint here can see, and a parameter at the end of its
/// range is where an index goes past one.
#[test]
fn no_front_end_breaks_with_its_parameters_at_the_ends_of_their_ranges() {
    assert_survives(Abuse::Corners);
}

/// A tempo reaches every synced time as a divisor, and nothing upstream checks it.
#[test]
fn no_front_end_breaks_when_the_tempo_jumps_or_is_not_a_number() {
    assert_survives(Abuse::Tempo);
}

/// Only panics are checked here; `no_front_end_holds_on_to_a_bad_sample` is the rest.
#[test]
fn no_front_end_panics_on_samples_that_are_not_finite() {
    assert_survives(Abuse::Samples);
}

/// Feed `P` a NaN and then an overflow, and name whichever of them it did not get over.
fn poison_left_by<P: crate::containment::Contained + Default>() -> Option<String> {
    const BLOCK: usize = 256;
    let gap = |what: &str| Some(format!("{}: {what}", P::NAME));
    let mut seed = 0x9e37_79b9u32;
    let clean: Vec<f32> = (0..BLOCK)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        })
        .collect();
    let mut holed = clean.clone();
    holed[7] = 0.0;

    // One that is fed NaN where the other is fed silence. They play alike or the NaN
    // reached something.
    let (mut fed_nan, mut fed_zero) = (
        crate::headless::Rig::<P>::new(48_000.0, BLOCK),
        crate::headless::Rig::<P>::new(48_000.0, BLOCK),
    );
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut poisoned = clean.clone();
        poisoned[7] = bad;
        for (a, b) in [(&poisoned, &holed), (&clean, &clean)] {
            if fed_nan.process(a, a) != fed_zero.process(b, b) {
                return gap("a sample that was not finite changed more than itself");
            }
        }
    }

    // Finite going in, so only the output can give it away.
    let loud = vec![f32::MAX; BLOCK];
    let mut rig = crate::headless::Rig::<P>::new(48_000.0, BLOCK);
    let ((), calls) = crate::alloc_guard::allocations_during(|| {
        for _ in 0..8 {
            rig.fails_silent(&loud, &loud);
        }
    });
    if rig.panicked() {
        return gap("an overflow panicked");
    }
    if calls > 0 {
        return gap("recovering from an overflow called the allocator");
    }
    // A delay hands the loud block back once, as an echo, and that is a second overflow.
    const ECHOED: usize = 800;
    for block in 0..2 * ECHOED {
        if rig.fails_silent(&clean, &clean) && block >= ECHOED {
            return gap("an overflow was still there after its echo");
        }
    }
    None
}

/// A sample that is not finite costs itself, and an overflow costs the tail at most.
#[test]
fn no_front_end_holds_on_to_a_bad_sample() {
    let left: Vec<String> = for_every_front_end!(poison_left_by)
        .iter()
        .filter_map(|check| check())
        .collect();
    assert!(left.is_empty(), "{}", left.join("\n"));
}

/// Every control can be set by typing what it shows.
///
/// A host and the entry field under a dial both hand back the text the control wrote, and a
/// formatter with no parser beside it refuses that text in silence. Comparing the text
/// rather than the value is what allows a readout to round.
#[test]
fn every_control_reads_back_its_own_text() {
    // The even count lands on a centre and the odd one just either side of it, where a
    // signed readout can round to a negative zero.
    let places = || {
        [40, 99]
            .into_iter()
            .flat_map(|n| (0..=n).map(move |k| k as f32 / n as f32))
    };
    let suite = suite_params();
    let mut refused = std::collections::BTreeMap::new();
    for (plugin, params) in &suite {
        for (_, ptr, _) in params.param_map() {
            for place in places() {
                // SAFETY: `params` outlives every pointer its map hands out.
                let (name, shown, back) = unsafe {
                    let shown = ptr.normalized_value_to_string(place, true);
                    let back = ptr
                        .string_to_normalized_value(&shown)
                        .map(|at| ptr.normalized_value_to_string(at, true));
                    (ptr.name().to_string(), shown, back)
                };
                if back.as_ref() != Some(&shown) {
                    refused
                        .entry(format!("{plugin}: {name}"))
                        .or_insert(format!("{shown:?} came back as {back:?}"));
                }
            }
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

/// Every oscillator's Shape is the same control: a triangle, a sine in the middle, a square.
///
/// The box the panels share draws whatever range it is handed, so a Shape that starts at
/// the sine cannot reach a triangle and looks like a different control.
#[test]
fn every_shape_runs_from_triangle_through_sine_to_square() {
    let mut wrong = Vec::new();
    let mut seen = 0;
    for (plugin, params) in &suite_params() {
        for (_, ptr, _) in params.param_map() {
            // SAFETY: `params` outlives every pointer its map hands out.
            let (name, read) = unsafe {
                let read = [0.0, 0.5, 1.0].map(|at| ptr.normalized_value_to_string(at, true));
                (ptr.name().to_string(), read)
            };
            if !name.ends_with(" Shape") {
                continue;
            }
            seen += 1;
            if read != ["Triangle", "Sine", "Square"] {
                wrong.push(format!("{plugin}: {name} reads {read:?}"));
            }
        }
    }
    assert!(seen > 0, "no control is called Shape");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every front end's controls, by the name its panel renders under.
fn suite_params(
) -> [(&'static str, Box<dyn nice_plug::prelude::Params>); crate::headless::FrontEnd::ALL.len()] {
    [
        ("lab", Box::new(crate::LabParams::default())),
        ("delay", Box::new(front::delay::DelayParams::default())),
        ("reverb", Box::new(front::reverb::ReverbParams::default())),
        (
            "tremolo",
            Box::new(front::tremolo::TremoloParams::default()),
        ),
        (
            "micropitch",
            Box::new(front::micropitch::MicropitchParams::default()),
        ),
        ("mega", Box::new(front::mega::MegaParams::default())),
        ("mono", Box::new(front::mono::MonoParams::default())),
        (
            "multitap",
            Box::new(front::multitap::MultitapParams::default()),
        ),
        (
            "modulation",
            Box::new(front::modulation::ModulationParams::default()),
        ),
        ("phaser", Box::new(front::phaser::PhaserParams::default())),
        ("spring", Box::new(front::spring::SpringParams::default())),
        (
            "flutter",
            Box::new(front::flutter::FlutterParams::default()),
        ),
        ("ring", Box::new(front::ring::RingParams::default())),
        ("settle", Box::new(front::settle::SettleParams::default())),
        (
            "voicing",
            Box::new(front::voicing::VoicingParams::default()),
        ),
        (
            "cascade",
            Box::new(front::cascade::CascadeParams::default()),
        ),
        (
            "character",
            Box::new(front::character::CharacterParams::default()),
        ),
    ]
}
