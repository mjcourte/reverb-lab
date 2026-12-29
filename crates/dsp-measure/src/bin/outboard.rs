//! What a reverb nobody here can open does, read from recordings of it.
//!
//!     cargo run --release -p dsp-measure --bin outboard -- --signals out/signals.wav
//!     cargo run --release -p dsp-measure --bin outboard -- --wav take.wav --bypass dry.wav
//!     cargo run --release -p dsp-measure --bin outboard -- --preset Cloud
//!     cargo run --release -p dsp-measure --bin outboard -- --null a.wav b.wav
//!
//! `--signals` writes the file to play into the box. `--wav` reads what came back, and
//! `--preset` plays the same file through this instrument, so both are read by one method.
//!
//! **Record the box bypassed first.** That take is the only place the round trip's delay
//! and gain can be read: a fully wet reverb smears whatever marker it is sent, so without
//! `--bypass` the take is lined up on its own first arrival and its predelay is lost.
//!
//! `--null` asks whether two takes are one signal. Two passes of one setting that do not
//! null hold something moving; two settings that do null are one processor.
//!
//! A click describes the box completely only while nothing in it moves. With modulation or
//! a pitch shifter on, every figure here is a reading of one pass.

use dsp_core::DenormalGuard;
use dsp_measure::{
    align, decay, diffuse_tail, echo_density, engine_for, hf_share, levels, mean_density,
    mixing_time_secs, noise_burst, octave_band, onset, peakiness, pitch_spread, preset, read_wav,
    schroeder_edc, throb, width_db, write_wav, Ir, BLOCK, OCTAVE_CENTERS, SAMPLE_RATE as SR,
};
use std::io::{Error, Result};

/// Silence ahead of the first event, so a recording started late still holds it.
const LEAD_SECS: f32 = 0.5;
/// Silence after each event. T30 needs the tail to fall 35 dB, so this reads a decay time
/// a little under twice itself.
const GAP_SECS: f32 = 30.0;

const CLICK: f32 = 0.5;
const NOISE_SECS: f32 = 1.0;
const TONE_HZ: f32 = 1_000.0;
const TONE_SECS: f32 = 4.0;
const TONE_PEAK: f32 = 0.25;

/// Below this the fit is not a straight line and its T60 is not a decay time.
const MIN_R_SQUARED: f32 = 0.98;
/// A bypassed path leaving more than this is not a clean one.
const CLEAN_DB: f32 = -60.0;

/// The range the wobble is read over, in seconds after the click.
const THROB_SECS: (f32, f32) = (1.0, 5.0);
/// Window over the tone's tail: 1.4 s, which resolves about a cent at the tone.
const TONE_WINDOW: usize = 1 << 16;
/// How far from the tone still counts as the tone having wandered.
const WANDER_CENTS: f32 = 100.0;
/// How far from it a partial has to be to have been shifted there. Clear of the wander's
/// own skirt, and nearer than the whole tone a shifter's smallest musical step is.
const SHIFTED_CENTS: f32 = 150.0;

/// One thing played: when, for how long, and how much of it reaches each side.
struct Event {
    at: usize,
    held: usize,
    sides: (f32, f32),
    signal: Vec<f32>,
}

/// The test file's events, in order: a click to both sides, to the left, to the right,
/// then the noise and the tone to both.
fn events(gap: f32) -> Vec<Event> {
    let tone = (0..(TONE_SECS * SR) as usize)
        .map(|k| {
            // Whole cycles counted out, so the phase does not lose precision as it runs.
            let phase = (k as f32 * TONE_HZ % SR) / SR;
            TONE_PEAK * (std::f32::consts::TAU * phase).sin()
        })
        .collect();
    let mut at = (LEAD_SECS * SR) as usize;
    [
        ((1.0, 1.0), vec![CLICK]),
        ((1.0, 0.0), vec![CLICK]),
        ((0.0, 1.0), vec![CLICK]),
        ((1.0, 1.0), noise_burst(SR, NOISE_SECS)),
        ((1.0, 1.0), tone),
    ]
    .into_iter()
    .map(|(sides, signal)| {
        let event = Event {
            at,
            held: signal.len(),
            sides,
            signal,
        };
        at += event.held + (gap * SR) as usize;
        event
    })
    .collect()
}

fn signals(gap: f32) -> Ir {
    let events = events(gap);
    let last = events.last().expect("the list is not empty");
    let len = last.at + last.held + (gap * SR) as usize;
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    for event in &events {
        for (k, x) in event.signal.iter().enumerate() {
            left[event.at + k] = x * event.sides.0;
            right[event.at + k] = x * event.sides.1;
        }
    }
    Ir {
        left,
        right,
        sample_rate: SR,
    }
}

fn load(path: &str) -> Result<Ir> {
    let ir = read_wav(path).map_err(|e| Error::other(format!("{path}: {e}")))?;
    if ir.sample_rate != SR {
        return Err(Error::other(format!(
            "{path} is at {} Hz and every figure here is taken at {SR}",
            ir.sample_rate
        )));
    }
    Ok(ir)
}

/// The test file through a preset, wet.
fn render(name: &str, gap: f32) -> Ir {
    let mut settings = preset(name);
    settings.levels.mix = 1.0;
    let (mut engine, routing) = engine_for(&settings);
    let fed = signals(gap);
    let mut out = Ir {
        left: vec![0.0; fed.len()],
        right: vec![0.0; fed.len()],
        sample_rate: SR,
    };
    let _guard = DenormalGuard::new();
    let mut at = 0;
    while at < fed.len() {
        let to = (at + BLOCK).min(fed.len());
        engine.process(
            &routing,
            &fed.left[at..to],
            &fed.right[at..to],
            &mut out.left[at..to],
            &mut out.right[at..to],
        );
        at = to;
    }
    out
}

/// What an event left behind: from its start, or with `after` from when it stopped.
fn cut(take: &Ir, lag: isize, event: &Event, gap: f32, after: bool) -> Result<Ir> {
    let skip = if after { event.held } else { 0 };
    let from = (event.at + skip) as isize + lag;
    let len = event.held - skip + (gap * SR) as usize;
    if from < 0 || from as usize + len > take.len() {
        return Err(Error::other(format!(
            "the take is {:.1} s and does not reach the event at {:.1} s and the {gap} s after \
             it: was it recorded to the end, and with the same --gap?",
            take.duration_secs(),
            event.at as f32 / SR
        )));
    }
    let from = from as usize;
    Ok(Ir {
        left: take.left[from..from + len].to_vec(),
        right: take.right[from..from + len].to_vec(),
        sample_rate: SR,
    })
}

fn energy(x: &[f32]) -> f64 {
    x.iter().map(|&x| x as f64 * x as f64).sum()
}

fn ratio_db(a: f64, b: f64) -> f64 {
    10.0 * ((a + 1e-30) / (b + 1e-30)).log10()
}

fn or_dash(v: Option<f32>, digits: usize) -> String {
    v.filter(|v| v.is_finite())
        .map_or("-".into(), |v| format!("{v:.digits$}"))
}

fn report(take: &Ir, lag: isize, gap: f32) -> Result<()> {
    let events = events(gap);
    let click = cut(take, lag, &events[0], gap, false)?;
    let secs = |s: usize| s as f32 / SR;

    println!("Decay, from the click to both sides, left channel");
    println!("     band      T60");
    let mut mid = None;
    for hz in OCTAVE_CENTERS {
        let fit = decay(&schroeder_edc(&octave_band(&click.left, hz, SR)), SR)
            .filter(|d| d.r_squared >= MIN_R_SQUARED)
            .map(|d| d.t60);
        if hz == TONE_HZ {
            mid = fit;
        }
        println!("  {hz:4.0} Hz  {:>7}", or_dash(fit, 2));
    }
    // A tail still loud at the end of its gap runs into the next event, and a flat one is
    // the noise floor being read as reverb.
    let second = SR as usize;
    let end = click.len() - second.min(click.len());
    println!(
        "  last second of the gap against the first: {:.0} dB",
        ratio_db(
            energy(&click.left[end..]),
            energy(&click.left[..second.min(click.len())])
        )
    );

    println!("\nBloom, in ms after the click");
    println!("  side    arrival   risen    peak   10%    50%    90% of the energy");
    for (name, x) in [("left", &click.left), ("right", &click.right)] {
        match onset(x, SR) {
            Some(o) => println!(
                "  {name:<6} {:8.1} {:7.0} {:7.0} {:5.0}  {:5.0}  {:5.0}",
                o.arrival * 1e3,
                o.risen * 1e3,
                o.peak * 1e3,
                o.energy[0] * 1e3,
                o.energy[1] * 1e3,
                o.energy[2] * 1e3
            ),
            None => println!("  {name:<6} silent"),
        }
    }
    if let Some(t60) = mid {
        let filled = |q: f32| -(1.0 - q).ln() * t60 / (6.0 * 10f32.ln()) * 1e3;
        println!(
            "  a plain decay of the 1 kHz T60:  {:5.0}  {:5.0}  {:5.0}",
            filled(0.1),
            filled(0.5),
            filled(0.9)
        );
    }

    println!("\nGrain");
    let profile = echo_density(&click.left, SR, 25.0, 5.0);
    for (a, b) in [(0.0, 0.1), (0.1, 0.3), (0.3, 0.8), (0.8, 2.0)] {
        println!(
            "  echo density {:4.0}-{:<4.0} ms   {:>6}",
            a * 1e3,
            b * 1e3,
            or_dash(mean_density(&profile, a, b), 3)
        );
    }
    println!(
        "  mixing time            {:>6} ms",
        or_dash(mixing_time_secs(&profile).map(|t| t * 1e3), 0)
    );
    // The reference decays as the take does, so the two are read over the same fall.
    let ideal = diffuse_tail(SR, 6.0, mid.unwrap_or(gap));
    let early = (2 * second).min(click.len());
    println!(
        "  ringing                {:>6.1} %   an ideal tail {:.1} %",
        peakiness(&click.left[..early], SR).0,
        peakiness(&ideal[..2 * second], SR).0
    );
    println!(
        "  level wobble           {:>6} %   an ideal tail {:.1} %",
        or_dash(Some(throb(&click.left, SR, THROB_SECS.0, THROB_SECS.1)), 1),
        throb(&ideal, SR, THROB_SECS.0, THROB_SECS.1)
    );

    println!("\nMovement, from the tail of a {TONE_HZ:.0} Hz tone");
    let tail = cut(take, lag, &events[4], gap, true)?;
    println!("  window        centre    spread   loudest below       loudest above");
    for k in 0..3 {
        let from = k * TONE_WINDOW;
        if from + TONE_WINDOW > tail.len() {
            break;
        }
        let read = levels(&tail.left[from..from + TONE_WINDOW], SR, TONE_WINDOW);
        let (centre, spread) = pitch_spread(&read, TONE_HZ, WANDER_CENTS);
        let edge = 2f32.powf(WANDER_CENTS / 1200.0);
        let tone = read.loudest_in((TONE_HZ / edge, TONE_HZ * edge)).1;
        let clear = 2f32.powf(SHIFTED_CENTS / 1200.0);
        let below = read.loudest_in((20.0, TONE_HZ / clear));
        let above = read.loudest_in((TONE_HZ * clear, 20_000.0));
        println!(
            "  {:.1}-{:.1} s  {centre:+6.1} c  {spread:6.1} c  {:6.0} Hz {:+5.0} dB  {:6.0} Hz {:+5.0} dB",
            secs(from),
            secs(from + TONE_WINDOW),
            below.0,
            below.1 - tone,
            above.0,
            above.1 - tone
        );
    }

    println!("\nPlacement");
    println!(
        "  width, sides against middle   {:+.1} dB",
        width_db(&click, 0)
    );
    for (name, event) in [("left", &events[1]), ("right", &events[2])] {
        let one = cut(take, lag, event, gap, false)?;
        println!(
            "  a click on the {name:<5} comes back left over right by {:+.1} dB",
            ratio_db(energy(&one.left), energy(&one.right))
        );
    }
    let noise = cut(take, lag, &events[3], gap, true)?;
    println!(
        "  share of the noise's tail above 1 kHz   {:.3}",
        hf_share(&noise.left, SR)
    );
    Ok(())
}

const USAGE: &str = "usage: outboard --signals FILE | --wav FILE [--bypass FILE] | \
                     --preset NAME | --null FILE FILE   [--gap SECS]";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |flag: &str, n: usize| -> Result<Option<&str>> {
        match args.iter().position(|a| a == flag) {
            None => Ok(None),
            Some(at) => match args.get(at + n) {
                Some(v) => Ok(Some(v)),
                None => Err(Error::other(format!("{flag} wants a value\n{USAGE}"))),
            },
        }
    };
    let gap = match after("--gap", 1)? {
        None => GAP_SECS,
        Some(v) => v
            .parse()
            .ok()
            .filter(|g: &f32| (1.0..=120.0).contains(g))
            .ok_or_else(|| Error::other("--gap is 1 to 120 seconds"))?,
    };

    if let Some(path) = after("--signals", 1)? {
        let file = signals(gap);
        write_wav(path, &file).map_err(Error::other)?;
        println!("wrote {path}, {:.1} s at {SR} Hz", file.duration_secs());
        for e in events(gap) {
            println!(
                "  {:7.1} s   {:.3} s to left {} right {}",
                e.at as f32 / SR,
                e.held as f32 / SR,
                e.sides.0,
                e.sides.1
            );
        }
        return Ok(());
    }

    if let (Some(a), Some(b)) = (after("--null", 1)?, after("--null", 2)?) {
        match align(&load(a)?, &load(b)?) {
            Some(n) => println!(
                "{b} is {a} {:+} samples later at {:+.4}x, leaving {:.1} dB",
                n.lag, n.gain, n.residual_db
            ),
            None => println!("the two share nothing"),
        }
        return Ok(());
    }

    if let Some(name) = after("--preset", 1)? {
        println!("{name}, through this instrument, wet\n");
        return report(&render(name, gap), 0, gap);
    }

    let Some(path) = after("--wav", 1)? else {
        return Err(Error::other(USAGE));
    };
    let take = load(path)?;
    println!("{path}, {:.1} s\n", take.duration_secs());
    let lag = if let Some(dry) = after("--bypass", 1)? {
        let path = align(&signals(gap), &load(dry)?)
            .ok_or_else(|| Error::other(format!("{dry} holds nothing of the test file")))?;
        println!(
            "round trip {} samples at {:+.4}x, leaving {:.1} dB\n",
            path.lag, path.gain, path.residual_db
        );
        if path.residual_db > CLEAN_DB {
            return Err(Error::other(format!(
                "{dry} is not the test file with a delay and a gain, so the path is not clean \
                 or --gap differs: fix that before reading a take through it"
            )));
        }
        path.lag
    } else {
        let first = events(gap)[0].at as isize;
        let searched = Ir {
            left: take.left[..take.len().min((gap * SR) as usize)].to_vec(),
            right: Vec::new(),
            sample_rate: SR,
        };
        let arrival = onset(&searched.left, SR)
            .ok_or_else(|| Error::other("the take opens on silence, with no click in it"))?
            .arrival;
        println!("no --bypass, so lined up on the first arrival: times exclude the predelay\n");
        (arrival * SR).round() as isize - first
    };
    report(&take, lag, gap)
}
