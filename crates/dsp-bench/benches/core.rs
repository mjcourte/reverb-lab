//! What each component costs and what each setting adds to the engine.
//!
//!     cargo bench -p dsp-bench --no-default-features --bench core

use criterion::Criterion;
use dsp_bench::{row, Signal, BLOCK, SAMPLE_RATE};
use dsp_core::controls::delay::DelaySetting;
use dsp_core::instrument::engine::BUTTERWORTH_Q;
use dsp_core::{
    erb_hz, Analysis, Biquad, DelayPair, DenormalGuard, DensitySpine, DuckSettings, Dynamics,
    Engine, Fdn, Gate, GateSettings, LengthenSetting, Levels, Limiter, Loudness, Partials,
    Resonance, ResonanceDetector, Resynth, Sensitivity, Settings, StereoDelay, StereoProcessor,
    Suppressor, TankAmps, Tap, Voiced, VoicesSetting, MAX_BELLS, MAX_TAPS, MAX_VOICES,
};
use std::hint::black_box;

const MAX_DELAY_SECS: f32 = 4.0;

type Pair = (Vec<f32>, Vec<f32>);

fn pair() -> Pair {
    (vec![0.0; BLOCK], vec![0.0; BLOCK])
}

fn network(c: &mut Criterion) {
    let mut group = c.benchmark_group("fdn/lines");
    for lines in [1, 2, 4, 8, 16] {
        let setup = || {
            let mut fdn = Fdn::new(SAMPLE_RATE);
            let mut spine = DensitySpine::new(1.0);
            spine.set_max_lines(lines);
            spine.apply_to(&mut fdn);
            fdn.set_t60(2.0);
            fdn.prepare(SAMPLE_RATE, BLOCK);
            (fdn, pair())
        };
        row(
            &mut group,
            &lines.to_string(),
            BLOCK,
            Signal::Noise,
            setup,
            |(fdn, (ol, or)), l, r| {
                fdn.process(l, r, ol, or);
                black_box((ol, or));
            },
        );
    }
    group.finish();
}

/// The network at full density with `bells` resonances lengthened, the bells already
/// glided in: what lengthening costs on top of the loop, at rest and with every bell live.
fn lengthening(c: &mut Criterion) {
    let mut group = c.benchmark_group("fdn/lengthen");
    for bells in [0, 1, 4, MAX_BELLS] {
        let setup = move || {
            let mut fdn = Fdn::new(SAMPLE_RATE);
            DensitySpine::new(1.0).apply_to(&mut fdn);
            fdn.set_t60(2.0);
            fdn.prepare(SAMPLE_RATE, BLOCK);
            fdn.set_resonances((0..bells).map(|k| Resonance {
                id: k as u32,
                hz: 200.0 * 1.5f32.powi(k as i32),
                bandwidth_hz: erb_hz(200.0 * 1.5f32.powi(k as i32)) / 3.0,
                factor: 3.0,
            }));
            let (mut l, mut r) = pair();
            for _ in 0..64 {
                fdn.process(&l.clone(), &r.clone(), &mut l, &mut r);
            }
            (fdn, pair())
        };
        row(
            &mut group,
            &bells.to_string(),
            BLOCK,
            Signal::Noise,
            setup,
            |(fdn, (ol, or)), l, r| {
                fdn.process(l, r, ol, or);
                black_box((ol, or));
            },
        );
    }
    group.finish();
}

/// `count` taps spread over the line, with a repeat long enough to keep it busy.
fn tapped(count: usize) -> DelaySetting {
    let mut taps = [Tap::default(); MAX_TAPS];
    for (k, tap) in taps.iter_mut().enumerate() {
        tap.spacing = k as f32;
    }
    DelaySetting {
        feedback: (0.5, 0.5),
        taps,
        tap_count: count,
        ..DelaySetting::default()
    }
}

fn delays(c: &mut Criterion) {
    let mut group = c.benchmark_group("delay");
    for taps in [1, 2, 4] {
        let setup = || {
            let mut delay = StereoDelay::new(SAMPLE_RATE, MAX_DELAY_SECS);
            tapped(taps).apply_to(&mut delay);
            (delay, pair())
        };
        row(
            &mut group,
            &format!("taps/{taps}"),
            BLOCK,
            Signal::Noise,
            setup,
            |(delay, (ol, or)), l, r| {
                delay.process(l, r, ol, or);
                black_box((ol, or));
            },
        );
    }
    // The engine's early stage, which runs whether or not anything hears it.
    row(
        &mut group,
        "pair",
        BLOCK,
        Signal::Noise,
        || {
            let mut early = DelayPair::new(SAMPLE_RATE, MAX_DELAY_SECS, BLOCK);
            for delay in early.delays_mut() {
                DelaySetting::default().apply_to(delay);
            }
            (early, pair(), pair())
        },
        |(early, a, b), l, r| {
            early.process(l, r, (&mut a.0, &mut a.1), (&mut b.0, &mut b.1));
            black_box((a, b));
        },
    );
    group.finish();
}

/// One per-sample stereo stage, as a row of its own.
fn stage<S>(
    c: &mut Criterion,
    name: &str,
    setup: impl Fn() -> S,
    mut sample: impl FnMut(&mut S, f32, f32) -> (f32, f32),
) {
    let mut group = c.benchmark_group("stage");
    row(
        &mut group,
        name,
        BLOCK,
        Signal::Noise,
        || (setup(), pair()),
        |(stage, (ol, or)), l, r| {
            for k in 0..l.len() {
                (ol[k], or[k]) = sample(stage, l[k], r[k]);
            }
            black_box((ol, or));
        },
    );
    group.finish();
}

fn stages(c: &mut Criterion) {
    for (name, ratio) in [("gate/off", 1.0), ("gate/on", 8.0)] {
        let setup = || {
            let mut gate = Gate::new(SAMPLE_RATE);
            gate.set_ratio(ratio);
            gate
        };
        stage(c, name, setup, |gate, l, r| gate.process_sample(l, r, l, r));
    }
    for (name, amount) in [("duck/off", 0.0), ("duck/on", 12.0)] {
        let setup = || {
            let mut duck = Dynamics::new(SAMPLE_RATE);
            duck.set_amount_db(amount);
            duck
        };
        stage(c, name, setup, |duck, l, r| duck.process_sample(l, r, l, r));
    }
    for (name, ceiling) in [("limiter/under", 0.0), ("limiter/over", -18.0)] {
        let setup = || {
            let mut limiter = Limiter::new(SAMPLE_RATE);
            limiter.set_ceiling_db(ceiling);
            limiter
        };
        stage(c, name, setup, |limiter, l, r| limiter.process_sample(l, r));
    }
    for (name, drive) in [("tank/off", 0.0), ("tank/on", 0.5)] {
        let setup = || {
            let mut tank = TankAmps::new(SAMPLE_RATE);
            tank.set_drive(drive);
            tank
        };
        stage(c, name, setup, |tank, l, r| {
            let (l, r) = (tank.drive_in(0, l), tank.drive_in(1, r));
            (tank.recover(0, l), tank.recover(1, r))
        });
    }
    stage(
        c,
        "wet filters",
        || {
            (
                [Biquad::highpass(200.0, BUTTERWORTH_Q, SAMPLE_RATE); 2],
                [Biquad::lowpass(6_000.0, BUTTERWORTH_Q, SAMPLE_RATE); 2],
            )
        },
        |(hp, lp), l, r| {
            (
                lp[0].process(hp[0].process(l)),
                lp[1].process(hp[1].process(r)),
            )
        },
    );
    stage(
        c,
        "loudness",
        || Loudness::new(0.4, SAMPLE_RATE),
        |loudness, l, r| {
            loudness.observe(l, r);
            (l, r)
        },
    );
}

/// The whole chain, one setting moved off the default per row.
///
/// The settings are applied every block, as the plugin applies them.
fn engine(c: &mut Criterion) {
    let base = Settings::default();
    let rows = [
        ("default", base),
        ("lines 8", Settings { lines: 8, ..base }),
        ("lines 4", Settings { lines: 4, ..base }),
        (
            "modulation off",
            Settings {
                late_mod_depth: 0.0,
                matrix_depth: 0.0,
                ..base
            },
        ),
        (
            "delays unfed",
            Settings {
                levels: Levels {
                    input_to_delay: 0.0,
                    ..base.levels
                },
                ..base
            },
        ),
        (
            "delays heard",
            Settings {
                early: [tapped(1); 2],
                levels: Levels {
                    delay_level: 1.0,
                    early_b: 1.0,
                    ..base.levels
                },
                ..base
            },
        ),
        (
            "four taps",
            Settings {
                early: [tapped(4); 2],
                ..base
            },
        ),
        (
            "gate on",
            Settings {
                gate: GateSettings {
                    ratio: 8.0,
                    ..base.gate
                },
                ..base
            },
        ),
        (
            "duck on",
            Settings {
                duck: DuckSettings {
                    amount_db: 12.0,
                    ..base.duck
                },
                ..base
            },
        ),
        (
            "wet filters on",
            Settings {
                post_hp_hz: 200.0,
                post_lp_hz: 6_000.0,
                ..base
            },
        ),
        (
            "tank on",
            Settings {
                tank_drive: 0.5,
                ..base
            },
        ),
        // The Lab's Late controls, which cut the network into strides and run a detector
        // each: lengthened alone, then fed back as well, then the voices into it.
        (
            "lengthened",
            Settings {
                lengthen: LengthenSetting {
                    factor: 3.0,
                    ..base.lengthen
                },
                ..base
            },
        ),
        (
            "lengthened, fed back",
            Settings {
                lengthen: LengthenSetting {
                    factor: 3.0,
                    feedback: 0.5,
                    ..base.lengthen
                },
                ..base
            },
        ),
        (
            "late voices",
            Settings {
                voices: VoicesSetting {
                    intervals: [(12.0, 0.5), (19.0, 0.3), (0.0, 0.0), (-12.0, 0.3)],
                    ..base.voices
                },
                ..base
            },
        ),
    ];
    let mut group = c.benchmark_group("engine");
    for (name, settings) in rows {
        let setup = || {
            let mut engine = Engine::new(SAMPLE_RATE, BLOCK, MAX_DELAY_SECS, 0.5);
            engine.prepare(SAMPLE_RATE, BLOCK, MAX_DELAY_SECS, 0.5);
            (engine, pair())
        };
        row(
            &mut group,
            name,
            BLOCK,
            Signal::Noise,
            setup,
            |(engine, (ol, or)), l, r| {
                let routing = settings.apply_to(engine);
                engine.process(&routing, l, r, ol, or);
                black_box((ol, or));
            },
        );
    }
    // What applying the settings costs before any audio runs. It is paid once a block, so
    // the figure a sample doubles when the block halves.
    for block in [64, BLOCK] {
        row(
            &mut group,
            &format!("settings only/{block}"),
            block,
            Signal::Noise,
            || Engine::new(SAMPLE_RATE, BLOCK, MAX_DELAY_SECS, 0.5),
            |engine, _, _| {
                black_box(base.apply_to(engine));
            },
        );
    }
    group.finish();
}

/// A detector over the default span, at one sharpness and order.
fn detector(sharpness: f32, order: usize) -> ResonanceDetector {
    let analysis = Analysis {
        sharpness,
        order,
        ..Analysis::default()
    };
    ResonanceDetector::new(analysis, Sensitivity::default(), SAMPLE_RATE)
}

/// What looking costs, which is only a bin count.
///
/// The detector is `order` biquads and a multiply-add per bin per sample, plus a median
/// per bin per block, so every row here is a row about how many bins there are. The
/// sharpness rows should come out linear and the span rows should match the bin count the
/// narrower band builds; a row that does not is the median, which is the one part whose
/// cost is not per sample.
fn resonance(c: &mut Criterion) {
    let mut group = c.benchmark_group("resonance/sharpness");
    for sharpness in [1.0f32, 2.0, 3.0, 6.0] {
        let bins = detector(sharpness, 2).len();
        row(
            &mut group,
            &format!("{sharpness:.0} ({bins} bins)"),
            BLOCK,
            Signal::Noise,
            || detector(sharpness, 2),
            |d, l, r| {
                d.process(l, r);
                black_box(d.prominence_db());
            },
        );
    }
    group.finish();

    // Order changes the work per bin and not the bin count, so this is the one row that
    // isolates the filter from everything else the detector does.
    let mut group = c.benchmark_group("resonance/order");
    for order in [1usize, 2, 4] {
        row(
            &mut group,
            &order.to_string(),
            BLOCK,
            Signal::Noise,
            || detector(3.0, order),
            |d, l, r| {
                d.process(l, r);
                black_box(d.prominence_db());
            },
        );
    }
    group.finish();

    // What a narrowed analysis span is worth, which is the reason to narrow one.
    let mut group = c.benchmark_group("resonance/span");
    for (name, span_hz) in [
        ("40..16k", (40.0f32, 16_000.0f32)),
        ("40..300", (40.0, 300.0)),
        ("2k..8k", (2_000.0, 8_000.0)),
    ] {
        let build = move || {
            let analysis = Analysis {
                span_hz,
                ..Analysis::default()
            };
            ResonanceDetector::new(analysis, Sensitivity::default(), SAMPLE_RATE)
        };
        let bins = build().len();
        row(
            &mut group,
            &format!("{name} ({bins} bins)"),
            BLOCK,
            Signal::Noise,
            build,
            |d, l, r| {
                d.process(l, r);
                black_box(d.prominence_db());
            },
        );
    }
    group.finish();
}

/// The detector and suppressor together, because the suppressor cannot run without one.
///
/// The scratch pair is here rather than in the closure: the contract forbids allocating
/// in `process`, and a bench that allocated a block each iteration would be timing the
/// allocator.
struct Acting {
    detector: ResonanceDetector,
    suppressor: Suppressor,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Acting {
    fn new(band: (f32, f32), threshold_db: f32) -> Self {
        let dials = Sensitivity {
            threshold_db,
            ..Sensitivity::default()
        };
        let detector = ResonanceDetector::new(Analysis::default(), dials, SAMPLE_RATE);
        let mut suppressor = Suppressor::new(&detector, SAMPLE_RATE);
        suppressor.set_amount(1.0);
        suppressor.set_band(band);
        Self {
            detector,
            suppressor,
            left: vec![0.0; BLOCK],
            right: vec![0.0; BLOCK],
        }
    }

    fn step(&mut self, l: &[f32], r: &[f32]) {
        self.left.copy_from_slice(l);
        self.right.copy_from_slice(r);
        self.detector.process(l, r);
        self.suppressor.drive(&self.detector, l, r);
        self.suppressor.process(&mut self.left, &mut self.right);
    }
}

/// What acting costs on top of looking.
///
/// Flat noise flags nothing at the default threshold, so the first row is the price of a
/// suppressor that has found nothing, which is the price most of the time. The rest drop
/// the threshold far enough that every bin in the band flags, which puts every bell in
/// that band in the cascade: the worst case, and the one a real-time budget has to be
/// built against.
fn suppress(c: &mut Criterion) {
    let mut group = c.benchmark_group("resonance/suppress");
    let full = Analysis::default().span_hz;
    for (name, band, threshold) in [
        ("resting, nothing found", full, 6.0f32),
        ("every bell live, 40..16k", full, -60.0),
        ("every bell live, 150..350", (150.0f32, 350.0f32), -60.0),
        ("every bell live, 2k..8k", (2_000.0, 8_000.0), -60.0),
    ] {
        row(
            &mut group,
            name,
            BLOCK,
            Signal::Noise,
            move || Acting::new(band, threshold),
            |p, l, r| {
                p.step(l, r);
                black_box(p.suppressor.cut_db());
            },
        );
    }
    group.finish();
}

/// A detector and the partials read off it, block by block.
struct Following {
    detector: ResonanceDetector,
    partials: Partials,
}

impl Following {
    fn new(threshold_db: f32) -> Self {
        let dials = Sensitivity {
            threshold_db,
            ..Sensitivity::default()
        };
        Self {
            detector: ResonanceDetector::new(Analysis::default(), dials, SAMPLE_RATE),
            partials: Partials::new(SAMPLE_RATE),
        }
    }

    fn step(&mut self, l: &[f32], r: &[f32]) {
        self.detector.process(l, r);
        self.partials.update(&self.detector, l.len());
    }
}

/// What following partials costs on top of looking.
///
/// The reading and the follower run once a block, over the flagged summits, so their cost
/// is per partial and not per sample. Flat noise flags nothing at the default threshold,
/// which is the resting price; a threshold far below anything makes every summit in noise
/// a partial and fills the follower to its bound, which is the worst case.
fn partials(c: &mut Criterion) {
    let mut group = c.benchmark_group("resonance/partials");
    for (name, threshold) in [
        ("resting, nothing found", 6.0f32),
        ("every summit a partial", -60.0),
    ] {
        row(
            &mut group,
            name,
            BLOCK,
            Signal::Noise,
            move || Following::new(threshold),
            |p, l, r| {
                p.step(l, r);
                black_box(p.partials.partials());
            },
        );
    }
    group.finish();
}

/// An oscillator bank sounding a fixed set of partials, and the blocks it writes into.
struct Voicing {
    resynth: Resynth,
    tones: Vec<Voiced>,
    out: (Vec<f32>, Vec<f32>),
    sides: Sides,
}

/// What a voicing writes: one sum, two sides placed from the centre, or two sides placed
/// from where each partial sits in an input it reads.
#[derive(Clone, Copy)]
enum Sides {
    One,
    Centre,
    Image,
}

impl Voicing {
    fn new(voices: usize, intervals: &[(f32, f32)], sides: Sides) -> Self {
        let mut resynth = Resynth::new(SAMPLE_RATE);
        resynth.set_intervals(intervals);
        let tones = (0..voices as u32)
            .map(|k| Voiced {
                id: k,
                hz: 110.0 * (k + 1) as f32,
                level_db: -30.0,
            })
            .collect();
        Self {
            resynth,
            tones,
            out: (vec![0.0; BLOCK], vec![0.0; BLOCK]),
            sides,
        }
    }

    fn step(&mut self, l: &[f32], r: &[f32]) {
        self.resynth.set_tones(self.tones.iter().copied());
        let (a, b) = (&mut self.out.0, &mut self.out.1);
        match self.sides {
            Sides::One => self.resynth.process(a),
            Sides::Centre => self.resynth.process_stereo(false, a, b),
            Sides::Image => {
                self.resynth.process_stereo(true, a, b);
                self.resynth.listen(l, r);
            }
        }
    }
}

/// What sounding partials costs, which is voices times intervals.
///
/// Each oscillator is a complex rotation and a gain glide a sample, with one `sin_cos`
/// per oscillator per block, so the rows should scale only with the product.
/// Two sides add a second glide and product an oscillator. Reading the image adds a
/// rotation and four one-poles a voice, which is what Stereo costs in place of a second
/// detector.
fn resynth(c: &mut Criterion) {
    let mut group = c.benchmark_group("resynth");
    let octaves = [(0.0f32, 1.0f32), (12.0, 0.5), (-12.0, 0.5), (19.0, 0.25)];
    let all = MAX_VOICES;
    for (name, voices, intervals, sides) in [
        ("8 voices, unison", 8usize, &octaves[..1], Sides::One),
        ("32 voices, unison", all, &octaves[..1], Sides::One),
        (
            "32 voices, one interval, from the image",
            all,
            &octaves[..1],
            Sides::Image,
        ),
        ("32 voices, 4 intervals", all, &octaves[..], Sides::One),
        (
            "32 voices, 4 intervals, two sides",
            all,
            &octaves[..],
            Sides::Centre,
        ),
        (
            "32 voices, 4 intervals, from the image",
            all,
            &octaves[..],
            Sides::Image,
        ),
    ] {
        row(
            &mut group,
            name,
            BLOCK,
            Signal::Noise,
            move || Voicing::new(voices, intervals, sides),
            |v, l, r| {
                v.step(l, r);
                black_box(&v.out);
            },
        );
    }
    // A square on every voice, which runs each oscillator's odd harmonics up to the
    // fifteenth through one recurrence where a sine reads its rotation.
    row(
        &mut group,
        "32 voices, 4 intervals, square",
        BLOCK,
        Signal::Noise,
        move || {
            let mut v = Voicing::new(all, &octaves, Sides::One);
            v.resynth.set_shape(1.0);
            v
        },
        |v, l, r| {
            v.step(l, r);
            black_box(&v.out);
        },
    );
    group.finish();
}

fn main() {
    // The caller's job at the boundary, which here is this function.
    let _denormals = DenormalGuard::new();
    let mut c = dsp_bench::criterion();
    network(&mut c);
    lengthening(&mut c);
    delays(&mut c);
    stages(&mut c);
    engine(&mut c);
    resonance(&mut c);
    suppress(&mut c);
    partials(&mut c);
    resynth(&mut c);
    c.final_summary();
}
