//! What each front end costs a player, through its own `process`.
//!
//!     cargo bench -p dsp-bench --bench plugin

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion};
use dsp_bench::dsp_plugins::front::{
    cascade::BitShopCascade, character::BitShopCharacter, delay::BitShopDelay,
    flutter::BitShopFlutter, mega::BitShopMega, micropitch::BitShopMicropitch,
    modulation::BitShopModulation, mono::BitShopMono, multitap::BitShopMultitap,
    phaser::BitShopPhaser, reverb::BitShopReverb, ring::BitShopRing, settle::BitShopSettle,
    spring::BitShopSpring, tremolo::BitShopTremolo, voicing::BitShopVoicing,
};
use dsp_bench::dsp_plugins::headless::{FrontEnd, Rig, StereoBlock};
use dsp_bench::dsp_plugins::meters::{Balance, Meters};
use dsp_bench::dsp_plugins::BitShopLab;
use dsp_bench::{row, Signal, BLOCK, SAMPLE_RATE};
use std::hint::black_box;

type Group<'a> = BenchmarkGroup<'a, WallTime>;

/// One plugin as a row, with `settings` moved off its defaults by parameter id.
macro_rules! play {
    ($group:expr, $name:expr, $block:expr, $signal:expr, $plugin:ty, $settings:expr) => {
        row(
            $group,
            $name,
            $block,
            $signal,
            || {
                let mut rig = Rig::<$plugin>::new(SAMPLE_RATE, $block);
                for &(id, value) in $settings {
                    rig.set(id, value);
                }
                rig
            },
            |rig, l, r| {
                black_box(rig.process(l, r));
            },
        )
    };
}

/// A match rather than a list, so a front end added to the suite does not compile until it
/// has a row.
fn at_defaults(group: &mut Group, front_end: FrontEnd, signal: Signal) {
    let name = front_end.label();
    match front_end {
        FrontEnd::Lab => play!(group, name, BLOCK, signal, BitShopLab, &[]),
        FrontEnd::Delay => play!(group, name, BLOCK, signal, BitShopDelay, &[]),
        FrontEnd::Reverb => play!(group, name, BLOCK, signal, BitShopReverb, &[]),
        FrontEnd::Tremolo => play!(group, name, BLOCK, signal, BitShopTremolo, &[]),
        FrontEnd::Micropitch => play!(group, name, BLOCK, signal, BitShopMicropitch, &[]),
        FrontEnd::Mega => play!(group, name, BLOCK, signal, BitShopMega, &[]),
        FrontEnd::Mono => play!(group, name, BLOCK, signal, BitShopMono, &[]),
        FrontEnd::Multitap => play!(group, name, BLOCK, signal, BitShopMultitap, &[]),
        FrontEnd::Modulation => play!(group, name, BLOCK, signal, BitShopModulation, &[]),
        FrontEnd::Phaser => play!(group, name, BLOCK, signal, BitShopPhaser, &[]),
        FrontEnd::Spring => play!(group, name, BLOCK, signal, BitShopSpring, &[]),
        FrontEnd::Flutter => play!(group, name, BLOCK, signal, BitShopFlutter, &[]),
        FrontEnd::Ring => play!(group, name, BLOCK, signal, BitShopRing, &[]),
        FrontEnd::Settle => play!(group, name, BLOCK, signal, BitShopSettle, &[]),
        FrontEnd::Voicing => play!(group, name, BLOCK, signal, BitShopVoicing, &[]),
        FrontEnd::Cascade => play!(group, name, BLOCK, signal, BitShopCascade, &[]),
        FrontEnd::Character => play!(group, name, BLOCK, signal, BitShopCharacter, &[]),
    }
}

fn suite(c: &mut Criterion) {
    for (name, signal) in [
        ("suite", Signal::Noise),
        ("silence", Signal::Silence),
        ("denormal", Signal::Denormal),
    ] {
        let mut group = c.benchmark_group(name);
        for front_end in FrontEnd::ALL {
            at_defaults(&mut group, front_end, signal);
        }
        group.finish();
    }
}

/// The same audio in shorter blocks, so what rises is the work done once a block.
fn block_size(c: &mut Criterion) {
    let mut group = c.benchmark_group("block/lab");
    for block in [64, 512] {
        let name = block.to_string();
        play!(&mut group, &name, block, Signal::Noise, BitShopLab, &[]);
    }
    group.finish();
}

/// One feature of the Lab, out of circuit and in it.
fn toggles(c: &mut Criterion) {
    type Settings = &'static [(&'static str, f32)];
    let features: [(&str, Settings, Settings); 5] = [
        ("gate", &[("gaterat", 1.0)], &[("gaterat", 8.0)]),
        ("duck", &[("duckamt", 0.0)], &[("duckamt", 12.0)]),
        (
            "wet filters",
            &[],
            &[("posthp", 200.0), ("postlp", 6_000.0)],
        ),
        ("late mod", &[("lmoddep", 0.0)], &[("lmoddep", 0.3)]),
        // The enum's index: 4 lines against 16.
        ("16 lines over 4", &[("llines", 2.0)], &[("llines", 4.0)]),
    ];
    for (name, off, on) in features {
        let mut group = c.benchmark_group(format!("toggle/{name}"));
        play!(&mut group, "off", BLOCK, Signal::Noise, BitShopLab, off);
        play!(&mut group, "on", BLOCK, Signal::Noise, BitShopLab, on);
        group.finish();
    }
}

fn meters(c: &mut Criterion) {
    let mut group = c.benchmark_group("meters");
    // Loading a block and running nothing, which every other row here also pays.
    row(
        &mut group,
        "floor",
        BLOCK,
        Signal::Noise,
        || StereoBlock::new(BLOCK),
        |block, l, r| {
            block.with(l, r, |buffer| {
                black_box(buffer);
            })
        },
    );
    row(
        &mut group,
        "balance",
        BLOCK,
        Signal::Noise,
        || {
            let mut balance = Balance::new();
            balance.prepare(SAMPLE_RATE);
            (balance, Meters::new(), StereoBlock::new(BLOCK))
        },
        |(balance, meters, block), l, r| {
            block.with(l, r, |buffer| {
                balance.observe_input(buffer, true);
                balance.observe_output(black_box(buffer), meters);
            });
            black_box(meters.balance_db());
        },
    );
    group.finish();
}

/// The Cascade's voices fed back, off and at the Climbing Hall's half.
///
/// On noise, which holds few partials, so this is the floor of what the voices cost. The
/// ceiling is every voice sounding, which is `core`'s resynth row at one interval read from
/// the image.
fn cascade_feedback(c: &mut Criterion) {
    let mut group = c.benchmark_group("toggle/voice feedback");
    play!(&mut group, "off", BLOCK, Signal::Noise, BitShopCascade, &[]);
    play!(
        &mut group,
        "on",
        BLOCK,
        Signal::Noise,
        BitShopCascade,
        &[("csfb", 0.5)]
    );
    group.finish();
}

fn main() {
    let mut c = dsp_bench::criterion();
    meters(&mut c);
    suite(&mut c);
    block_size(&mut c);
    toggles(&mut c);
    cascade_feedback(&mut c);
    c.final_summary();
}
