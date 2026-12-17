//! The BitShop plugins: five VST3/CLAP front ends over one `dsp-core`.
//!
//! One crate exports several plugins, because `nice_export_clap!` and `nice_export_vst3!`
//! each take one or more plugin types: the suite is one bundle and one build rather than a
//! fork per product (ADR-0053). What they share is below [`front`] and not between the front
//! ends themselves:
//!
//! | tier | what it holds |
//! |---|---|
//! | [`units`] | the host-facing choices, and how a typed value reads back |
//! | [`params`] | the parameter groups a front end composes, and the Lab's whole set |
//! | [`engine`] | the one resolve from parameters to [`dsp_core::Settings`], and the render |
//! | [`front`] | one module per exported plugin |
//!
//! `editor`, `assets`, `background`, `help` and `raster` are the panel's own, and `headless`
//! draws any of it without a host. A `use` pointing down that table is expected; one pointing
//! up wants a reason (ADR-0054, ADR-0055). The root re-exports the public types flat, so the
//! tiers are a reading order for this crate and not a tax on the crates above it.
//!
//! Every parameter is exposed through the plain plugin API as a named, ranged, formattable
//! value, so a host such as REAPER builds a working generic panel even though `editor`
//! provides a custom one. That is a constraint rather than a leftover: a control that cannot
//! be expressed that way does not belong in a plugin here.
//!
//! # Signal flow
//!
//! The chain itself is [`dsp_core::Engine`], whose header carries the diagram and the
//! table of what the feeds reach. It lives there rather than here so that a preset can be
//! measured through the path it describes (R53); this crate decides what the parameters
//! are, what the panel shows, and how a host's smoothed values become the engine's level
//! ramps.
//!
//! Five controls decide what you hear: the two input feeds, the send between the halves,
//! and the two output levels. Series and parallel are positions on them rather than a
//! routing mode (ADR-0029, R21), and the positions worth knowing are in the engine's
//! header.
//!
//! A feed and a level are not the same control seen twice: a feed decides what a half is
//! given, a level decides what it returns, and a tail already ringing hears which one you
//! moved.

pub mod editor;
pub mod engine;
pub mod front;
pub mod headless;
mod help;
pub mod meters;
pub mod params;
mod presets;
pub(crate) mod raster;
pub mod units;
pub mod userpresets;

pub(crate) use crate::engine::EngineState;
pub use crate::front::lab::{BitShopLab, TITLE};
pub use crate::params::{
    ContinuumGroup, DynamicsGroup, EarlyGroup, EarlyMixGroup, GateGroup, LabParams, LateGroup,
    LateMixGroup, LimiterGroup, MicropitchGroup, MonitorGroup, NetworkShapeGroup, OutputGroup,
    RoutingGroup, TailGroup, TapsGroup, TremGroup,
};
pub use crate::units::{
    delay_norm_from_ms, delay_time_ms, Device, GatePosition, InputMode, LineCount, MixTopology,
    ModShape, TempoDivision, DELAY_TIME_MS, MAX_MOD_DEPTH_MS,
};

pub(crate) use crate::engine::EngineParams;
pub(crate) use crate::params::audible_halves;

/// The vendor every front end in the suite reports to the host.
///
/// One copy, because a host groups plugins by it, and a suite that disagrees with itself
/// about its own vendor is listed twice.
pub const VENDOR_NAME: &str = "BitShop";

/// Delay-line allocation bound. Changing this reallocates on `initialize`, never in
/// `process`.
pub(crate) const MAX_DELAY_SECS: f32 = 2.0;

/// Pre-delay allocation bound, in milliseconds.
///
/// Both bounds sit at the root because all three tiers reach for them: a range promises
/// them, the tempo clamp respects them, and `prepare` allocates against them. A range that
/// outgrew one would ask in `process` for memory nobody reserved.
pub(crate) const MAX_PREDELAY_MS: f32 = 500.0;

/// The size the Lab opens at.
///
/// Public because `cargo xtask render` draws at this size by default, and a build tool
/// guessing the editor size is a build tool that goes stale. It used to be the size of the
/// background artwork, because the ground was a bitmap the window was built to fit; with
/// the ground painted it is the size the columns want, and `editor` owns that claim.
pub const DEFAULT_EDITOR_SIZE: (u32, u32) = editor::WINDOW;

use nice_plug::prelude::*;

nice_export_clap!(
    front::lab::BitShopLab,
    front::delay::BitShopDelay,
    front::flutter::BitShopFlutter,
    front::tremolo::BitShopTremolo,
    front::micropitch::BitShopMicropitch,
    front::mega::BitShopMega,
    front::mono::BitShopMono,
    front::multitap::BitShopMultitap,
    front::reverb::BitShopReverb,
    front::modulation::BitShopModulation,
    front::phaser::BitShopPhaser,
    front::spring::BitShopSpring,
    front::ring::BitShopRing
);
nice_export_vst3!(
    front::lab::BitShopLab,
    front::delay::BitShopDelay,
    front::flutter::BitShopFlutter,
    front::tremolo::BitShopTremolo,
    front::micropitch::BitShopMicropitch,
    front::mega::BitShopMega,
    front::mono::BitShopMono,
    front::multitap::BitShopMultitap,
    front::reverb::BitShopReverb,
    front::modulation::BitShopModulation,
    front::phaser::BitShopPhaser,
    front::spring::BitShopSpring,
    front::ring::BitShopRing
);

#[cfg(test)]
mod tests {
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
    /// missing — the factory carries the names.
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
        // drawn, rendered, or scanned for glyphs. The spring is why this changed — it was
        // written, tested and documented, then left out of `nice_export_clap!`, and the
        // whole suite passed, because the one place that counts plugins was counting a
        // literal. Lab is the `+ 1`: it is the whole parameter set rather than a view of
        // some of it, so it is not in the enum.
        assert_eq!(
            clap_ids.len(),
            crate::headless::FrontEnd::ALL.len() + 1,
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
}

#[cfg(test)]
mod export_tests {
    /// Both export macros name every front end, once each.
    ///
    /// The test above this one hand-writes the list it checks, so it cannot see the macro
    /// at all — and the macro is where the failure lives. It shipped twice. The spring was
    /// written, tested and documented and left out of `nice_export_clap!`; then the Mega
    /// was listed **twice** in the CLAP list and left out of the VST3 one entirely, so it
    /// had no VST3 at all while every test passed, including the one whose comment says it
    /// exists to stop exactly this.
    ///
    /// The only thing that sees a macro invocation is its text, so this reads the source.
    /// Unusual, and the alternative is another hand-written list — which is the thing that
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

        // Lab is the + 1: it is the whole parameter set rather than a view of some of it,
        // so it is not in the enum.
        let want = crate::headless::FrontEnd::ALL.len() + 1;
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
