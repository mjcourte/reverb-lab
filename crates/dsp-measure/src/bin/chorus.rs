//! Does the continuum already reach a multi-voice chorus, and if not, what is in the way?
//!
//! R73's question, and it is a test of the project's central claim rather than a feature
//! request: an FDN with its matrix near identity, its lines at chorus lengths and its
//! modulation up *is* a bank of detuned voices summed, which is what a multi-voice chorus
//! is. If that is true the region earns a name beside Slapback and Plate; if it is not,
//! the reason is the result.
//!
//! Three things a chorus is, and all three are measured here rather than asserted:
//!
//! * **Voices.** A handful of copies a few milliseconds apart, not a continuum of them.
//!   Counted as arrivals in the first 60 ms of the impulse response.
//! * **Detune spread.** The copies disagree about pitch, by a few cents, continuously.
//!   Measured as the half-width in cents of the band holding 80 % of the energy around a
//!   steady carrier — a chorus widens the line, a reverb demolishes it.
//! * **No tail.** What is left after the voices should be nothing. Quoted as T60 at
//!   500 Hz, and as the share of energy more than 100 cents from the carrier, which is
//!   what a tail does to a sine that a chorus does not.
//!
//! **The tap-voiced rows measure a different structure and needed a fourth figure.** A
//! tri-chorus is several swept pickups on one delayed history, each with its own depth, and
//! they all sit at one centre time — so the first three figures go blind. The arrival
//! counter smears them into one arrival, because they *are* at one delay. Detune spread
//! reads how far the line is widened, and two voices in antiphase widen it exactly as far
//! as one voice does, since one is long whenever the other is short. Both rows read the
//! same, and so do a pair of rows that differ only in a voice's depth.
//!
//! Width is what does see them, because what distinguishes these arrangements is *which
//! side* is long while the other is short, which is a stereo quantity and not a spectral
//! one. It is reported for the tap rows alone: the network rows above it are a different
//! question, and a column they do not fill would read as a figure of zero rather than as
//! one nobody asked for.
//!
//! The reference is this plugin's own Chorus preset, which is the stereo delay rather than
//! the network: it is what the project already calls a chorus, so it is the figure the
//! network has to reach.

use dsp_core::{Levels, LfoShape, Settings, StereoDelay, Tap};
use dsp_measure::engine_for;
use dsp_measure::preset;
use dsp_measure::SAMPLE_RATE as SR;
use realfft::RealFftPlanner;

const CARRIER: f32 = 440.0;
/// The delay time the tap-voiced rows are centred on, in milliseconds.
const CENTRE_MS: f32 = 14.0;
/// Long enough that one bin is well under a cent at the carrier.
const WINDOW: usize = 1 << 18;

struct Reading {
    voices: usize,
    first_ms: f32,
    last_ms: f32,
    spread_cents: f32,
    far_share: f32,
    t60: Option<f32>,
}

fn run(settings: &Settings, input: &[f32]) -> Vec<f32> {
    let mut wet = *settings;
    // Wet only: the dry would set the peak every metric here floors against, and the
    // question is what the effect does rather than how much of it you hear.
    wet.levels.mix = 1.0;
    let (mut engine, routing) = engine_for(&wet);

    // Silence first, because the delay glides to its time over 50 ms from wherever the
    // engine was built. Without this the read pointer is still sweeping down from the
    // default 250 ms when the impulse arrives, and it sweeps straight past it: the first
    // run of this reported the Chorus preset as a single arrival at 0.0 ms, which is the
    // glide rather than the preset.
    let warm = (SR * 0.3) as usize;
    let mut fed = vec![0.0f32; warm];
    fed.extend_from_slice(input);

    let n = fed.len();
    let silence = vec![0.0f32; n];
    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut at = 0;
    while at < n {
        let take = 256.min(n - at);
        engine.process(
            &routing,
            &fed[at..at + take],
            &silence[at..at + take],
            &mut left[at..at + take],
            &mut right[at..at + take],
        );
        at += take;
    }
    left.drain(..warm);
    left
}

/// Both channels, for the questions that are about the field rather than the signal.
fn run_stereo(settings: &Settings, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut wet = *settings;
    wet.levels.mix = 1.0;
    let (mut engine, routing) = engine_for(&wet);

    let warm = (SR * 0.3) as usize;
    let mut fed = vec![0.0f32; warm];
    fed.extend_from_slice(input);
    let n = fed.len();
    let silence = vec![0.0f32; n];
    let (mut left, mut right) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut at = 0;
    while at < n {
        let take = 256.min(n - at);
        engine.process(
            &routing,
            &fed[at..at + take],
            &silence[at..at + take],
            &mut left[at..at + take],
            &mut right[at..at + take],
        );
        at += take;
    }
    left.drain(..warm);
    right.drain(..warm);
    (left, right)
}

/// Where each voice sits: its arrival time and its balance, +1 being hard right.
///
/// Balance by energy over a window rather than by peak height, because a voice panned
/// to the centre is two equal-power halves and reads quieter than a hard-panned one
/// sample for sample. R82 found that the first time, measuring taps.
fn field(settings: &Settings) -> Vec<(f32, f32)> {
    let n = (SR * 0.2) as usize;
    let mut impulse = vec![0.0f32; n];
    impulse[0] = 0.5;
    let (left, right) = run_stereo(settings, &impulse);
    let end = (60e-3 * SR) as usize;
    let mid: Vec<f32> = (0..end).map(|k| left[k].abs() + right[k].abs()).collect();
    let peak = mid.iter().fold(0.0f32, |m, s| m.max(*s));
    let floor = 0.1 * peak;
    let guard = (0.4e-3 * SR) as usize;
    let half = (0.5e-3 * SR) as usize;

    let mut out = Vec::new();
    let mut at = 0usize;
    for k in 1..end - 1 {
        if mid[k] < floor || mid[k] < mid[k - 1] || mid[k] <= mid[k + 1] {
            continue;
        }
        if !out.is_empty() && k - at <= guard {
            continue;
        }
        let lo = k.saturating_sub(half);
        let hi = (k + half).min(end - 1);
        let l: f32 = left[lo..=hi].iter().map(|s| s * s).sum();
        let r: f32 = right[lo..=hi].iter().map(|s| s * s).sum();
        let balance = if l + r > 0.0 { (r - l) / (r + l) } else { 0.0 };
        out.push((k as f32 * 1e3 / SR, balance));
        at = k;
    }
    out
}

/// Arrivals in the first `ms` milliseconds, as local maxima clear of a floor.
fn voices(ir: &[f32], ms: f32) -> (usize, f32, f32) {
    let end = (ms * 1e-3 * SR) as usize;
    let peak = ir[..end].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let floor = 0.1 * peak;
    let guard = (0.4e-3 * SR) as usize;
    let (mut count, mut first, mut last, mut at) = (0usize, 0.0f32, 0.0f32, 0usize);
    for k in 1..end - 1 {
        let mag = ir[k].abs();
        if mag < floor || mag < ir[k - 1].abs() || mag <= ir[k + 1].abs() {
            continue;
        }
        if count > 0 && k - at <= guard {
            continue;
        }
        let when = k as f32 * 1e3 / SR;
        if count == 0 {
            first = when;
        }
        last = when;
        count += 1;
        at = k;
    }
    (count, first, last)
}

/// How wide the carrier has become, in cents, and how much energy left its neighbourhood.
fn spread(tone: &[f32]) -> (f32, f32) {
    let start = tone.len().saturating_sub(WINDOW);
    let mut buf: Vec<f32> = tone[start..].to_vec();
    buf.resize(WINDOW, 0.0);
    // Hann, so the carrier's own leakage does not read as spread. A rectangular window
    // on a 440 Hz tone smears across tens of cents by itself, which is larger than the
    // effect being measured.
    for (k, s) in buf.iter_mut().enumerate() {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / WINDOW as f32).cos();
        *s *= w;
    }
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(WINDOW);
    let mut out = fft.make_output_vec();
    fft.process(&mut buf, &mut out).expect("fft");

    let hz_per_bin = SR / WINDOW as f32;
    let cents = |bin: usize| 1200.0 * ((bin as f32 * hz_per_bin) / CARRIER).log2();
    // Everything within an octave of the carrier is the carrier's neighbourhood; outside
    // it is a different question (the damping, the noise floor).
    let band: Vec<(f32, f32)> = out
        .iter()
        .enumerate()
        .skip(1)
        .map(|(bin, c)| (cents(bin), c.norm_sqr()))
        .filter(|(c, _)| c.abs() <= 1200.0)
        .collect();
    let total: f32 = band.iter().map(|(_, e)| e).sum();
    if total <= 0.0 {
        return (f32::NAN, f32::NAN);
    }
    let far: f32 = band
        .iter()
        .filter(|(c, _)| c.abs() > 100.0)
        .map(|(_, e)| e)
        .sum();

    // The half-width holding 80 % of the band's energy, grown outward from the carrier.
    let mut half = 0.0f32;
    let mut step = 0.5f32;
    while step <= 1200.0 {
        let inside: f32 = band
            .iter()
            .filter(|(c, _)| c.abs() <= step)
            .map(|(_, e)| e)
            .sum();
        if inside >= 0.8 * total {
            half = step;
            break;
        }
        step += 0.5;
    }
    (half, far / total)
}

fn read(settings: &Settings) -> Reading {
    let n = (SR * 1.5) as usize;
    let mut impulse = vec![0.0f32; n];
    impulse[0] = 0.5;
    let ir = run(settings, &impulse);
    let (voices, first_ms, last_ms) = voices(&ir, 60.0);

    let tone_len = WINDOW + (SR * 0.5) as usize;
    let tone: Vec<f32> = (0..tone_len)
        .map(|k| 0.25 * (std::f32::consts::TAU * CARRIER * k as f32 / SR).sin())
        .collect();
    let (spread_cents, far_share) = spread(&run(settings, &tone));

    let band = dsp_measure::octave_band(&ir, 500.0, SR);
    let edc = dsp_measure::schroeder_edc(&band);
    let t60 = dsp_measure::decay(&edc, SR)
        .filter(|d| d.r_squared >= 0.98)
        .map(|d| d.t60);

    Reading {
        voices,
        first_ms,
        last_ms,
        spread_cents,
        far_share,
        t60,
    }
}

/// The network alone, at the settings a chorus would need.
fn network(size: f32, density: f32, depth: f32, rate: f32, t60: f32) -> Settings {
    Settings {
        size,
        density,
        late_mod_depth: depth,
        late_mod_rate: rate,
        decay_secs: t60,
        lines: 8,
        predelay_ms: 0.0,
        // Straight through the network and nothing else.
        levels: Levels {
            input_to_delay: 0.0,
            input_to_reverb: 1.0,
            send: 0.0,
            delay_level: 0.0,
            late_level: 1.0,
            mix: 1.0,
            output_gain: 1.0,
            ..Default::default()
        },
        ..Settings::base()
    }
}

/// A chorus made of taps on one delay line, which is the structure a tri-chorus is.
///
/// Beside [`read`] rather than inside it because the two reach the instrument by different
/// routes: that one goes through `Settings`, which has one modulation depth and one phase
/// for the whole engine, and voices with their own depths cannot be said in it. This goes
/// straight to the component. Same analysis either way, so the figures are comparable.
fn run_delay(taps: &[Tap], depth_ms: f32, rate: f32, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut d = StereoDelay::new(SR, 0.2);
    d.set_times_ms(CENTRE_MS, CENTRE_MS);
    d.snap_times();
    d.set_feedback(0.0);
    d.set_damping_hz(20_000.0);
    d.set_modulation(depth_ms, rate, LfoShape::Sine, 0.0);
    d.set_taps(taps);
    // Full spread, so each voice sits where its own pan puts it rather than at its
    // channel's end. Otherwise three voices panned apart would still arrive as two.
    d.set_tap_spread(1.0);

    const BLOCK: usize = 256;
    let n = input.len();
    let silence = [0.0f32; BLOCK];
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    let (mut ol, mut or_) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for chunk in input.chunks(BLOCK) {
        let take = chunk.len();
        d.process(chunk, &silence[..take], &mut ol[..take], &mut or_[..take]);
        left.extend_from_slice(&ol[..take]);
        right.extend_from_slice(&or_[..take]);
    }
    (left, right)
}

fn read_taps(taps: &[Tap], depth_ms: f32, rate: f32) -> (Reading, f32) {
    let n = (SR * 1.5) as usize;
    let mut impulse = vec![0.0f32; n];
    impulse[0] = 0.5;
    let (ir, _) = run_delay(taps, depth_ms, rate, &impulse);
    let (voices, first_ms, last_ms) = voices(&ir, 60.0);

    let tone_len = WINDOW + (SR * 0.5) as usize;
    let tone: Vec<f32> = (0..tone_len)
        .map(|k| 0.25 * (std::f32::consts::TAU * CARRIER * k as f32 / SR).sin())
        .collect();
    let (tone_l, tone_r) = run_delay(taps, depth_ms, rate, &tone);
    let (spread_cents, far_share) = spread(&tone_l);

    // Width, because the two figures above cannot see these voices and this one can.
    // Arrivals and detune spread were built for the network, where voices sit at
    // different delay lengths; tap voices sit at one centre time and differ only in where
    // they are in the cycle, so the arrival counter smears them into one and the spread
    // reads the width of the line, which two opposed voices widen exactly as far as one
    // voice does. What changes is which side is long while the other is short, and that
    // is a stereo quantity.
    let width = dsp_measure::width_db(
        &dsp_measure::Ir {
            left: tone_l,
            right: tone_r,
            sample_rate: SR,
        },
        SR as usize,
    );

    let band = dsp_measure::octave_band(&ir, 500.0, SR);
    let edc = dsp_measure::schroeder_edc(&band);
    let t60 = dsp_measure::decay(&edc, SR)
        .filter(|d| d.r_squared >= 0.98)
        .map(|d| d.t60);

    (
        Reading {
            voices,
            first_ms,
            last_ms,
            spread_cents,
            far_share,
            t60,
        },
        width,
    )
}

/// A tap-voiced row: the shared columns, and the width only these rows have.
fn tap_row(name: &str, taps: &[Tap], depth_ms: f32, rate: f32) {
    let (r, width) = read_taps(taps, depth_ms, rate);
    let t60 = match r.t60 {
        Some(t) => format!("{t:6.2}"),
        None => format!("{:>6}", "-"),
    };
    println!(
        "  {:<34} {:>3}  {:>6.1} {:>6.1}  {:>7.1} {:>7.1}% {} {:>7.1}",
        name,
        r.voices,
        r.first_ms,
        r.last_ms,
        r.spread_cents,
        100.0 * r.far_share,
        t60,
        width
    );
}

/// One voice at a given phase, depth share and pan.
fn voice(phase_turns: f32, depth_scale: f32, pan: f32) -> Tap {
    Tap {
        phase_turns,
        depth_scale,
        pan,
        ..Tap::default()
    }
}
fn row(name: &str, r: &Reading) {
    let t60 = match r.t60 {
        Some(t) => format!("{t:6.2}"),
        None => format!("{:>6}", "-"),
    };
    println!(
        "  {:<34} {:>3}  {:>6.1} {:>6.1}  {:>7.1} {:>7.1}% {}",
        name,
        r.voices,
        r.first_ms,
        r.last_ms,
        r.spread_cents,
        100.0 * r.far_share,
        t60
    );
}

fn main() {
    println!("Is a multi-voice chorus a position on the density axis? (R73)\n");
    println!(
        "  {:<34} {:>3}  {:>6} {:>6}  {:>7} {:>8} {:>6} {:>7}",
        "setting", "n", "first", "last", "spread", "far", "T60", "width"
    );
    println!(
        "  {:-<34} {:-<3}  {:-<6} {:-<6}  {:-<7} {:-<8} {:-<6} {:-<7}",
        "", "", "", "", "", "", "", ""
    );

    // Voices as taps on one line, which is what a tri-chorus physically is: several
    // swept pickups on one history, each with its own depth trimmer and no mix control.
    // At 14 ms and 2 ms of depth throughout, so the rows differ only in how the voices
    // are arranged.
    const DEPTH: f32 = 2.0;
    const RATE: f32 = 0.8;
    tap_row("taps: one voice", &[voice(0.0, 1.0, 0.0)], DEPTH, RATE);
    tap_row(
        "taps: two voices, opposed",
        &[voice(0.0, 1.0, -1.0), voice(0.5, 1.0, 1.0)],
        DEPTH,
        RATE,
    );
    tap_row(
        "taps: three at 120, equal depth",
        &[
            voice(0.0, 1.0, -1.0),
            voice(1.0 / 3.0, 1.0, 0.0),
            voice(2.0 / 3.0, 1.0, 1.0),
        ],
        DEPTH,
        RATE,
    );
    tap_row(
        "taps: three at 120, 1/.6/.3",
        &[
            voice(0.0, 1.0, -1.0),
            voice(1.0 / 3.0, 0.6, 0.0),
            voice(2.0 / 3.0, 0.3, 1.0),
        ],
        DEPTH,
        RATE,
    );
    tap_row(
        "taps: three, one voice still",
        &[
            voice(0.0, 1.0, -1.0),
            voice(1.0 / 3.0, 0.6, 0.0),
            voice(2.0 / 3.0, 0.0, 1.0),
        ],
        DEPTH,
        RATE,
    );
    println!();

    let chorus = preset("Chorus");
    row("Chorus preset (the stereo delay)", &read(&chorus));
    let symphonic = preset("Symphonic");
    row("Symphonic preset (the network)", &read(&symphonic));
    let tristereo = preset("Tri-Stereo");
    row("Tri-Stereo preset (four rings)", &read(&tristereo));

    for depth in [0.2f32, 0.6, 1.5] {
        for density in [0.0f32, 0.15, 0.35] {
            let s = network(0.25, density, depth, 0.8, 0.15);
            row(
                &format!("network: size 0.25, density {density:.2}, depth {depth}"),
                &read(&s),
            );
        }
    }
    // How short the tail will go: a chorus has none, and the network always has some.
    for decay in [0.05f32, 0.1, 0.3] {
        let s = network(0.25, 0.15, 1.5, 0.8, decay);
        row(&format!("network: the same, decay {decay} s"), &read(&s));
    }
    // Controls: the same network grown up, and the same settings without modulation.

    row(
        "network: size 0.25, density 0.15, no sweep",
        &read(&network(0.25, 0.15, 0.0, 0.8, 0.15)),
    );
    row(
        "network: a small room (size 1.0, 0.8)",
        &read(&network(1.0, 0.8, 0.15, 0.7, 1.2)),
    );

    // Where the voices sit. A tri-stereo chorus is three of them across the field, so
    // the question is whether Width already puts them there.
    println!(
        "
  The field at the chorus setting, voice by voice. Balance is +1 hard right.
"
    );
    for (name, settings) in [
        (
            "Symphonic, width 0.0",
            Settings {
                width: 0.0,
                ..symphonic
            },
        ),
        ("Symphonic, width 1.0 (as shipped)", symphonic),
        (
            "Symphonic, 4 lines, width 1.0",
            Settings {
                lines: 4,
                ..symphonic
            },
        ),
        ("Tri-Stereo preset (four rings)", tristereo),
        (
            "the same at half separation",
            Settings {
                group_separation: 0.5,
                ..tristereo
            },
        ),
    ] {
        print!("  {name:<34}");
        for (ms, balance) in field(&settings) {
            print!("  {ms:5.1} ms {balance:+.2}");
        }
        println!();
    }

    println!(
        "\n  n is arrivals in the first 60 ms, first/last their times in ms. Spread is the\n  \
         half-width in cents holding 80 % of the energy around a {CARRIER:.0} Hz carrier, far is\n  \
         the share of it further than 100 cents out, and T60 is at 500 Hz."
    );
}
