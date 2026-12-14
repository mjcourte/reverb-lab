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
//! The reference is this plugin's own Chorus preset, which is the stereo delay rather than
//! the network: it is what the project already calls a chorus, so it is the figure the
//! network has to reach.

use realfft::RealFftPlanner;
use reverb_core::{presets, Engine, Levels, Settings};

const SR: f32 = 48_000.0;
const CARRIER: f32 = 440.0;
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
    let mut engine = Engine::new(SR, 256, 4.0, 0.5);
    let mut wet = *settings;
    // Wet only: the dry would set the peak every metric here floors against, and the
    // question is what the effect does rather than how much of it you hear.
    wet.levels.mix = 1.0;
    let routing = wet.apply_to(&mut engine);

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
    let mut engine = Engine::new(SR, 256, 4.0, 0.5);
    let mut wet = *settings;
    wet.levels.mix = 1.0;
    let routing = wet.apply_to(&mut engine);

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

    let band = reverb_measure::octave_band(&ir, 500.0, SR);
    let edc = reverb_measure::schroeder_edc(&band);
    let t60 = reverb_measure::decay(&edc, SR)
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
        "  {:<34} {:>3}  {:>6} {:>6}  {:>7} {:>8} {:>6}",
        "setting", "n", "first", "last", "spread", "far", "T60"
    );
    println!(
        "  {:-<34} {:-<3}  {:-<6} {:-<6}  {:-<7} {:-<8} {:-<6}",
        "", "", "", "", "", "", ""
    );

    let chorus = presets::all()
        .into_iter()
        .find(|p| p.name == "Chorus")
        .expect("the Chorus preset");
    row("Chorus preset (the stereo delay)", &read(&chorus.settings));
    let symphonic = presets::all()
        .into_iter()
        .find(|p| p.name == "Symphonic")
        .expect("the Symphonic preset");
    row("Symphonic preset (the network)", &read(&symphonic.settings));
    let tristereo = presets::all()
        .into_iter()
        .find(|p| p.name == "Tri-Stereo")
        .expect("the Tri-Stereo preset");
    row("Tri-Stereo preset (four rings)", &read(&tristereo.settings));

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
                ..symphonic.settings
            },
        ),
        ("Symphonic, width 1.0 (as shipped)", symphonic.settings),
        (
            "Symphonic, 4 lines, width 1.0",
            Settings {
                lines: 4,
                ..symphonic.settings
            },
        ),
        ("Tri-Stereo preset (four rings)", tristereo.settings),
        (
            "the same at half separation",
            Settings {
                group_separation: 0.5,
                ..tristereo.settings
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
