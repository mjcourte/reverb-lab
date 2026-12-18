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
    use crate::front::spring::BitShopSpring;
    use crate::front::tremolo::BitShopTremolo;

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
    use crate::front::spring::BitShopSpring;
    use crate::front::tremolo::BitShopTremolo;

    let checks = [
        first_allocating_block::<BitShopLab>,
        first_allocating_block::<BitShopDelay>,
        first_allocating_block::<BitShopFlutter>,
        first_allocating_block::<BitShopTremolo>,
        first_allocating_block::<BitShopMicropitch>,
        first_allocating_block::<BitShopMega>,
        first_allocating_block::<BitShopMono>,
        first_allocating_block::<BitShopMultitap>,
        first_allocating_block::<BitShopReverb>,
        first_allocating_block::<BitShopModulation>,
        first_allocating_block::<BitShopPhaser>,
        first_allocating_block::<BitShopSpring>,
        first_allocating_block::<BitShopRing>,
    ];
    assert_eq!(
        checks.len(),
        crate::headless::FrontEnd::ALL.len(),
        "a front end is exported but its `process` is not checked here"
    );

    let failures: Vec<String> = checks.iter().filter_map(|check| check()).collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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
    use crate::front::spring::BitShopSpring;
    use crate::front::tremolo::BitShopTremolo;

    let checks = [
        containment_gap::<BitShopLab>,
        containment_gap::<BitShopDelay>,
        containment_gap::<BitShopFlutter>,
        containment_gap::<BitShopTremolo>,
        containment_gap::<BitShopMicropitch>,
        containment_gap::<BitShopMega>,
        containment_gap::<BitShopMono>,
        containment_gap::<BitShopMultitap>,
        containment_gap::<BitShopReverb>,
        containment_gap::<BitShopModulation>,
        containment_gap::<BitShopPhaser>,
        containment_gap::<BitShopSpring>,
        containment_gap::<BitShopRing>,
    ];
    assert_eq!(
        checks.len(),
        crate::headless::FrontEnd::ALL.len(),
        "a front end is exported but its containment is not checked here"
    );

    let gaps: Vec<String> = checks.iter().filter_map(|check| check()).collect();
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
