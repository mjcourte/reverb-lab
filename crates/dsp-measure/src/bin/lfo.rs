//! What skew does to a sweep, and whether it survives being played (R78).
//!
//! The question the ticket raised is a null-result risk: at chorus depths the sweep is a
//! few samples, and a skewed sine may differ from a sine by less than the interpolator's
//! own noise. So this measures both ends — the shape itself, and a tone played through a
//! delay modulated by it.
//!
//! The figure that matters is **detune**, not shape. A sweep's pitch shift is its rate of
//! change: a delay lengthening at `r` seconds per second sounds `1200 log2(1 - r)` cents
//! flat. A symmetric sweep detunes equally either way; a skewed one spends less time
//! going up than coming down, so it detunes further one way than the other, and that
//! asymmetry is what "asymmetric sine-ish" means to a listener.

use dsp_core::{Levels, Lfo, LfoShape, Settings};
use dsp_measure::engine_for;
use dsp_measure::SAMPLE_RATE as SR;
use realfft::RealFftPlanner;

const CARRIER: f32 = 440.0;
const WINDOW: usize = 1 << 18;
/// A chorus setting, which is where the ticket expects the difference to vanish.
const DEPTH_MS: f32 = 1.5;
const RATE_HZ: f32 = 0.8;

/// The sweep's extremes of slope, in cents, at the depth and rate above.
///
/// Measured off the oscillator rather than derived, so a change to the warp shows up
/// here whatever its algebra.
fn detune(shape: LfoShape, skew: f32) -> (f32, f32, f32) {
    detune_with(|lfo| {
        lfo.set_shape(shape);
        lfo.set_skew(skew);
    })
}

/// The same three figures for any configuration of the oscillator, which is what the
/// shape axis needs: the landmarks are three of its points and the control has the rest.
fn detune_with(setup: impl Fn(&mut Lfo)) -> (f32, f32, f32) {
    let mut lfo = Lfo::new(RATE_HZ, SR);
    setup(&mut lfo);
    let steps = 1 << 16;
    let depth_samples = DEPTH_MS * 1e-3 * SR;
    // One cycle, sampled finely: the slope between neighbours is the rate of change in
    // samples per sample once scaled by how long the cycle is in samples.
    let cycle_samples = SR / RATE_HZ;
    let dt = cycle_samples / steps as f32;
    let (mut up, mut down, mut peak) = (0.0f32, 0.0f32, (0.0f32, f32::MIN));
    let mut last = lfo.value_offset(0.0);
    for k in 1..=steps {
        let p = k as f32 / steps as f32;
        let v = lfo.value_offset(p);
        if v > peak.1 {
            peak = (p, v);
        }
        let rate = (v - last) * depth_samples / dt;
        let cents = 1200.0 * (1.0 - rate).max(1e-6).log2();
        up = up.max(cents);
        down = down.min(cents);
        last = v;
    }
    (up, down, peak.0)
}

/// The extremes of detune a jittered sweep reaches, walked in time rather than sampled by
/// phase.
///
/// Separate from [`detune_with`] because the two measure different kinds of thing.
/// `detune_with` asks what *shape* the cycle has, and reads it by evaluating the
/// oscillator at phase offsets — which is exact for a shape and blind to anything with
/// state. The noise has state: it only moves in `advance`, so a phase sweep would read it
/// frozen at zero and report the blend as a quieter sweep rather than as a wobbling one.
/// Reading it here as several seconds of actual advancing is the only honest way round.
fn wander(jitter: f32) -> (f32, f32) {
    let mut lfo = Lfo::new(RATE_HZ, SR);
    lfo.set_jitter(jitter);
    let depth_samples = DEPTH_MS * 1e-3 * SR;
    let (mut up, mut down) = (0.0f32, 0.0f32);
    let mut last = lfo.value();
    // Several cycles, so the noise has time to reach the corners of its own distribution.
    for _ in 0..(SR * 20.0) as usize {
        lfo.advance(1);
        let v = lfo.value();
        // Samples per sample, since the step here is one sample.
        let rate = (v - last) * depth_samples;
        let cents = 1200.0 * (1.0 - rate).max(1e-6).log2();
        up = up.max(cents);
        down = down.min(cents);
        last = v;
    }
    (up, down)
}

/// How far the carrier's energy reaches above it and below it, in cents.
///
/// Two numbers rather than one, because the first version of this measured a symmetric
/// half-width and read 12.5 cents for every skew: a band drawn around the carrier cannot
/// see an asymmetry by construction. A sweep that goes up quickly and comes down slowly
/// spends most of its time flat and a little of it far sharp, so the two sides of the
/// line differ — which is the thing being asked about.
fn sides(tone: &[f32]) -> (f32, f32) {
    let start = tone.len().saturating_sub(WINDOW);
    let mut buf: Vec<f32> = tone[start..].to_vec();
    buf.resize(WINDOW, 0.0);
    for (k, s) in buf.iter_mut().enumerate() {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / WINDOW as f32).cos();
        *s *= w;
    }
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(WINDOW);
    let mut out = fft.make_output_vec();
    fft.process(&mut buf, &mut out).expect("fft");

    let hz_per_bin = SR / WINDOW as f32;
    let band: Vec<(f32, f32)> = out
        .iter()
        .enumerate()
        .skip(1)
        .map(|(bin, c)| {
            (
                1200.0 * ((bin as f32 * hz_per_bin) / CARRIER).log2(),
                c.norm_sqr(),
            )
        })
        .filter(|(c, _)| c.abs() <= 1200.0)
        .collect();

    // The edge of each side: where 97 % of that side's energy is inside. A high
    // percentile rather than a mean, because the interesting part of a skewed sweep is
    // the brief excursion, not where it sits most of the time.
    let edge = |above: bool| {
        let side: f32 = band
            .iter()
            .filter(|(c, _)| if above { *c > 0.0 } else { *c < 0.0 })
            .map(|(_, e)| e)
            .sum();
        if side <= 0.0 {
            return f32::NAN;
        }
        let mut step = 0.5f32;
        while step <= 1200.0 {
            let inside: f32 = band
                .iter()
                .filter(|(c, _)| {
                    if above {
                        *c > 0.0 && *c <= step
                    } else {
                        *c < 0.0 && *c >= -step
                    }
                })
                .map(|(_, e)| e)
                .sum();
            if inside >= 0.97 * side {
                return step;
            }
            step += 0.5;
        }
        f32::NAN
    };
    (edge(true), edge(false))
}

/// A tone through a chorus-length delay, wet only, with the sweep under test.
fn played(shape: LfoShape, skew: f32) -> Vec<f32> {
    let settings = Settings {
        delay_ms: (12.0, 12.0),
        feedback: (0.0, 0.0),
        mod_depth_ms: DEPTH_MS,
        mod_rate_hz: RATE_HZ,
        // The axis, which is what the oscillator reads: naming the landmark alone left
        // `apply_to` to write the default axis over it, so every shape measured as a sine.
        mod_shape_axis: shape.position(),
        mod_skew: skew,
        levels: Levels {
            input_to_delay: 1.0,
            input_to_reverb: 0.0,
            send: 0.0,
            delay_level: 1.0,
            late_level: 0.0,
            mix: 1.0,
            output_gain: 1.0,
            ..Default::default()
        },
        ..Settings::base()
    };
    let (mut engine, routing) = engine_for(&settings);

    let warm = (SR * 0.3) as usize;
    let n = warm + WINDOW + (SR * 0.5) as usize;
    let input: Vec<f32> = (0..n)
        .map(|k| {
            if k < warm {
                0.0
            } else {
                0.25 * (std::f32::consts::TAU * CARRIER * (k - warm) as f32 / SR).sin()
            }
        })
        .collect();
    let silence = vec![0.0f32; n];
    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut at = 0;
    while at < n {
        let take = 256.min(n - at);
        engine.process(
            &routing,
            &input[at..at + take],
            &silence[at..at + take],
            &mut left[at..at + take],
            &mut right[at..at + take],
        );
        at += take;
    }
    left.drain(..warm);
    left
}

fn main() {
    println!(
        "What skew does to a sweep of {DEPTH_MS} ms at {RATE_HZ} Hz, and to a {CARRIER:.0} Hz tone \
         played through it.\n"
    );
    println!(
        "  {:<10} {:>6}  {:>8} {:>8} {:>8}  {:>7} {:>7}",
        "shape", "skew", "peak at", "up", "down", "sharp", "flat"
    );
    println!(
        "  {:-<10} {:-<6}  {:-<8} {:-<8} {:-<8}  {:-<7} {:-<7}",
        "", "", "", "", "", "", ""
    );

    for shape in [LfoShape::Sine, LfoShape::Triangle, LfoShape::Square] {
        for skew in [-0.9f32, -0.5, 0.0, 0.5, 0.9] {
            let (up, down, peak) = detune(shape, skew);
            let (sharp, flat) = sides(&played(shape, skew));
            println!(
                "  {:<10} {:>+6.1}  {:>8.3} {:>+8.2} {:>+8.2}  {:>7.1} {:>7.1}",
                format!("{shape:?}"),
                skew,
                peak,
                up,
                down,
                sharp,
                flat
            );
        }
    }

    println!(
        "\n  Peak at is where in the cycle the sweep turns round, 0.25 being symmetric. Up and\n  \
         down are the extremes of detune in cents, computed from the sweep itself. Sharp and\n  \
         flat are how far the played tone's energy reaches each side of the carrier, in cents,\n  \
         to the 97th percentile of that side."
    );

    // The axis, read off the oscillator alone. No played tone here: what the first table
    // established is that the played figures track the computed ones, and these rows are
    // about the control's own behaviour rather than about whether a delay can carry it.
    println!("\n\nThe shape axis, and what bias and jitter do to the same sweep");
    println!(
        "  at {DEPTH_MS} ms and {RATE_HZ} Hz, so every row is the chorus setting with one \
         control moved\n"
    );
    println!(
        "  {:<22} {:>8} {:>8} {:>8}",
        "setting", "peak at", "up", "down"
    );
    println!("  {:-<22} {:-<8} {:-<8} {:-<8}", "", "", "", "");

    let row = |name: String, (up, down, peak): (f32, f32, f32)| {
        println!("  {name:<22} {peak:>8.3} {up:>+8.2} {down:>+8.2}");
    };

    for step in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
        row(
            format!("axis {step:+.1}"),
            detune_with(|lfo| lfo.set_shape_axis(step)),
        );
    }
    for bias in [0.0f32, 0.25, 0.5, 0.8, 1.0] {
        row(
            format!("sine, bias {bias:+.2}"),
            detune_with(|lfo| lfo.set_bias(bias)),
        );
    }
    println!();
    for jitter in [0.0f32, 0.25, 0.5, 1.0] {
        let (up, down) = wander(jitter);
        println!(
            "  {:<22} {:>8} {up:>+8.2} {down:>+8.2}",
            format!("sine, jitter {jitter:.2}"),
            "-"
        );
    }

    println!(
        "\n  The axis rows say what the square end costs. The detune scales with the edge the\n  \
         shape crosses at, which is SQUARE_EDGE, so the square end detunes about four times as\n  \
         far as the sine at the same depth. That is the trade the control makes and not a\n  \
         fault in it: a square sweep is a trill, and a trill is a pitch movement.\n\n  \
         Bias does two things rather than one. It moves the turnaround, as intended — `peak\n  \
         at` walks from a quarter to under a tenth — and it also steepens the sweep, because\n  \
         the shift's own slope is `(1 - 2bm)/norm` and that exceeds one near the trough. So\n  \
         the detune grows by about half over the bias range. It does not widen the excursion,\n  \
         which is the bound the delay depends on and is tested rather than printed here.\n\n  \
         Jitter trades sweep for wobble; it does not add wobble to a sweep. The figures fall\n  \
         as it rises because the oscillator is being mixed out, and at full jitter what is\n  \
         left is the noise alone — a few cents of wander at this depth. Measured over twenty\n  \
         seconds of advancing rather than by sampling a cycle, since the noise has state."
    );
}
