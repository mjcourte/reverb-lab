//! Does two lines in front of the tank make a room, a hall and a plate?
//!
//! The Reverb holds a twenty-two parameter stereo delay in front of the network and draws
//! none of it. The question a panel for it has to answer first is whether an early stage
//! made of two lines reading once each, with offsets, feedback, cross-feed and damping,
//! separates the three named rooms by more than the tank already does. The bar is that the
//! three measure apart from each other and that a reader can hear which is which.
//!
//! **The control's band floors at 20 ms**, which is `dsp-plugins/src/units.rs`'s
//! `DELAY_TIME_MS`, so each name is measured twice: once at times the panel can reach and
//! once at the times the name actually wants. The gap between those two rows is what the
//! floor costs, and a candidate that only works below the band is a candidate that needs
//! the band moved.
//!
//! Character stays at its base setting throughout. A tape machine in front of the tank is
//! a second axis, and a figure that moved under both would say nothing about either.
//!
//! The capture is `presets`', so the `tail alone` rows reproduce the table that bin
//! publishes: wet, a left-only impulse, 25 ms windows at a 5 ms hop. Three time layouts per
//! case rather than one, reported as a mean and a spread, because one capture of these
//! metrics is a hypothesis (ADR-0012).
//!
//! The answer is no, and `dsp-plugins/src/front/DEAD-ENDS.md` carries it with these
//! figures: the tank alone already orders the three names, and the early stage lowers all
//! of them by about the same amount instead of spreading them.

use dsp_core::instrument::presets;
use dsp_core::Settings;
use dsp_measure::{engine_for, SAMPLE_RATE as SR};

/// The shortest early time the Reverb's own control can ask for.
///
/// `dsp-plugins/src/units.rs` names it and says why the band starts there: what the Lab's
/// time controls were left covering is a delay into a reverb. An early reflection is the
/// case that band was not drawn for.
const BAND_FLOOR_MS: f32 = 20.0;

/// One early stage: two lines reading once each, plus their laps.
///
/// The offset is a fraction of that side's own time and sits outside the loop, so it is a
/// second arrival rather than a second time (`dsp-plugins/src/params/early.rs`).
#[derive(Clone, Copy)]
struct Early {
    time_ms: (f32, f32),
    offset: (f32, f32),
    /// The laps. Zero is one arrival a side and nothing after it.
    feedback: f32,
    crossfeed: f32,
    damping_hz: f32,
    /// How much of the stage is heard, and how hard it drives the tank.
    level: f32,
    send: f32,
}

impl Early {
    /// The same pattern with every time held at or above the band's floor.
    fn in_band(self) -> Self {
        Self {
            time_ms: (
                self.time_ms.0.max(BAND_FLOOR_MS),
                self.time_ms.1.max(BAND_FLOOR_MS),
            ),
            ..self
        }
    }

    fn on(self, mut settings: Settings) -> Settings {
        settings.early[0].time_ms = self.time_ms;
        settings.early[0].offset = self.offset;
        settings.early[0].feedback = (self.feedback, self.feedback);
        settings.early[0].crossfeed = (self.crossfeed, self.crossfeed);
        settings.early[0].damping_hz = self.damping_hz;
        settings.levels.delay_level = self.level;
        settings.levels.send = self.send;
        settings
    }
}

/// A name, and the three early layouts it is measured through.
///
/// The three are plausible readings of one room rather than a sweep: the point is that no
/// single lucky time pair decides the answer, which is what the spread column reports.
struct Candidate {
    preset: &'static str,
    layouts: [Early; 3],
}

/// What each name asks of the stage in front of it.
///
/// A room's first reflections come back in the low tens of milliseconds off surfaces that
/// absorb the top; a hall's arrive further out and darker still; a plate has no discrete
/// early pattern at all and is dense immediately, which is a short bright cluster with
/// enough laps that nothing in it is countable.
fn candidates() -> [Candidate; 3] {
    [
        Candidate {
            preset: "Room",
            layouts: [
                Early {
                    time_ms: (11.0, 17.0),
                    offset: (0.5, 0.5),
                    feedback: 0.30,
                    crossfeed: 0.30,
                    damping_hz: 6_000.0,
                    level: 0.50,
                    send: 0.70,
                },
                Early {
                    time_ms: (14.0, 21.0),
                    offset: (0.5, 0.4),
                    feedback: 0.30,
                    crossfeed: 0.30,
                    damping_hz: 6_000.0,
                    level: 0.50,
                    send: 0.70,
                },
                Early {
                    time_ms: (18.0, 26.0),
                    offset: (0.4, 0.5),
                    feedback: 0.30,
                    crossfeed: 0.30,
                    damping_hz: 6_000.0,
                    level: 0.50,
                    send: 0.70,
                },
            ],
        },
        Candidate {
            preset: "Plate",
            layouts: [
                Early {
                    time_ms: (4.0, 6.0),
                    offset: (0.5, 0.5),
                    feedback: 0.55,
                    crossfeed: 0.60,
                    damping_hz: 12_000.0,
                    level: 0.35,
                    send: 0.90,
                },
                Early {
                    time_ms: (5.0, 8.0),
                    offset: (0.5, 0.4),
                    feedback: 0.55,
                    crossfeed: 0.60,
                    damping_hz: 12_000.0,
                    level: 0.35,
                    send: 0.90,
                },
                Early {
                    time_ms: (7.0, 10.0),
                    offset: (0.4, 0.5),
                    feedback: 0.55,
                    crossfeed: 0.60,
                    damping_hz: 12_000.0,
                    level: 0.35,
                    send: 0.90,
                },
            ],
        },
        Candidate {
            preset: "Hall",
            layouts: [
                Early {
                    time_ms: (24.0, 38.0),
                    offset: (0.5, 0.5),
                    feedback: 0.25,
                    crossfeed: 0.20,
                    damping_hz: 4_000.0,
                    level: 0.45,
                    send: 0.70,
                },
                Early {
                    time_ms: (30.0, 45.0),
                    offset: (0.5, 0.4),
                    feedback: 0.25,
                    crossfeed: 0.20,
                    damping_hz: 4_000.0,
                    level: 0.45,
                    send: 0.70,
                },
                Early {
                    time_ms: (38.0, 55.0),
                    offset: (0.4, 0.5),
                    feedback: 0.25,
                    crossfeed: 0.20,
                    damping_hz: 4_000.0,
                    level: 0.45,
                    send: 0.70,
                },
            ],
        },
    ]
}

/// What one capture says: density over two windows, and the mixing time in milliseconds.
struct Row {
    early_80: Option<f32>,
    window_30_100: Option<f32>,
    mixing_ms: Option<f32>,
}

fn measure(settings: &Settings) -> Row {
    // Wet. Mix is a balance control rather than part of what the instrument does, and the
    // dry impulse sets the peak the density analyser floors against, so every window of
    // the tail falls below it and reads as no arrivals.
    let mut settings = *settings;
    settings.levels.mix = 1.0;
    let (mut engine, routing) = engine_for(&settings);

    let secs = (settings.decay_secs * 1.5).max(2.0);
    let n = (SR * secs) as usize;
    let mut input = vec![0.0f32; n];
    input[0] = 0.25;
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

    let profile = dsp_measure::echo_density(&left, SR, 25.0, 5.0);
    Row {
        early_80: dsp_measure::mean_density(&profile, 0.0, 0.080),
        window_30_100: dsp_measure::mean_density(&profile, 0.030, 0.100),
        mixing_ms: dsp_measure::mixing_time_secs(&profile).map(|s| s * 1e3),
    }
}

/// Mean and spread of whatever the three layouts reported, skipping the ones that said
/// nothing.
///
/// The spread is the whole width rather than a deviation: with three captures it is the
/// figure that can be read directly against the gap between two names, which is the
/// comparison the bar is about.
fn summarise(values: &[Option<f32>]) -> Option<(f32, f32)> {
    let got: Vec<f32> = values.iter().filter_map(|v| *v).collect();
    if got.is_empty() {
        return None;
    }
    let mean = got.iter().sum::<f32>() / got.len() as f32;
    let lo = got.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = got.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    Some((mean, hi - lo))
}

fn cell(summary: Option<(f32, f32)>, places: usize) -> String {
    match summary {
        Some((mean, spread)) => format!("{mean:>8.*} +-{spread:<6.*}", places, places),
        None => format!("{:>8} {:<8}", "-", ""),
    }
}

fn print_row(name: &str, case: &str, rows: &[Row]) {
    let early = summarise(&rows.iter().map(|r| r.early_80).collect::<Vec<_>>());
    let window = summarise(&rows.iter().map(|r| r.window_30_100).collect::<Vec<_>>());
    let mixing = summarise(&rows.iter().map(|r| r.mixing_ms).collect::<Vec<_>>());
    println!(
        "  {name:<8} {case:<18} {} {} {}",
        cell(early, 3),
        cell(window, 3),
        cell(mixing, 0)
    );
}

fn main() {
    println!(
        "Two lines in front of the tank, against the tank alone, at {} kHz.\n",
        SR / 1000.0
    );
    println!(
        "  {:<8} {:<18} {:>8} {:<8} {:>8} {:<8} {:>8} {:<8}",
        "preset", "case", "0-80 ms", "", "30-100", "", "mixing", ""
    );
    println!(
        "  {:-<8} {:-<18} {:-<8} {:-<8} {:-<8} {:-<8} {:-<8} {:-<8}",
        "", "", "", "", "", "", "", ""
    );

    let every = presets::reverb();
    for candidate in candidates() {
        let shipped = every
            .iter()
            .find(|p| p.name == candidate.preset)
            .unwrap_or_else(|| panic!("the {} preset", candidate.preset))
            .settings;

        // The control, and the row that has to reproduce `--bin presets`.
        print_row(candidate.preset, "tail alone", &[measure(&shipped)]);

        let in_band: Vec<Row> = candidate
            .layouts
            .iter()
            .map(|e| measure(&e.in_band().on(shipped)))
            .collect();
        print_row(candidate.preset, "early, in band", &in_band);

        // Only where the floor actually bites: for a hall the two rows would be the same
        // capture twice.
        if candidate
            .layouts
            .iter()
            .any(|e| e.time_ms.0 < BAND_FLOOR_MS || e.time_ms.1 < BAND_FLOOR_MS)
        {
            let wanted: Vec<Row> = candidate
                .layouts
                .iter()
                .map(|e| measure(&e.on(shipped)))
                .collect();
            print_row(candidate.preset, "early, as wanted", &wanted);
        }
        println!();
    }

    println!(
        "  Density as mean normalised echo density over the window, mixing time in\n  \
         milliseconds, each a mean of three time layouts with the whole spread beside it.\n  \
         A dash is \"never crossed\", not \"not measured\". `tail alone` is the preset as it\n  \
         ships and reproduces `--bin presets`. `in band` holds every time at or above the\n  \
         {BAND_FLOOR_MS:.0} ms the Reverb's own control floors at; `as wanted` is the pattern the name\n  \
         asks for, which for a room and a plate is below it."
    );
}
