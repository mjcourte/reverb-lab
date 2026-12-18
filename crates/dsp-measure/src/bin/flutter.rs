//! What sweeping a compressor's release time actually does to the sound.
//!
//! The idea is a tremolo the signal has to earn: release governs how fast gain reduction
//! recovers, so walking it makes the recovery alternately lazy and eager, and the
//! amplitude moves, but only where the compressor is working. The question this bin
//! exists to answer is how much it moves, and on what material, because release acts only
//! while gain reduction is coming *back* and different material gives it very different
//! amounts of recovering to do.
//!
//! Flutter depth here is the peak-to-peak swing of the output's envelope in decibels,
//! measured over the settled part of a run and with the flutter's own cycle as the
//! window. The same figure with the depth at zero is the control: whatever that reads is
//! the material's own envelope movement, and only the difference between the two belongs
//! to the compressor.

use dsp_core::Compressor;

const SR: f32 = 48_000.0;
const BLOCK: usize = 256;

/// Program material to drive the compressor with.
#[derive(Clone, Copy)]
enum Program {
    /// A tone that never stops. Release has only the detector's own ripple to govern.
    Steady(f32),
    /// Bursts with gaps: something to recover across, on a musical timescale.
    Bursts { hz: f32, on_blocks: usize },
    /// Plucked notes that decay to nothing, which is most real material.
    Decays { hz: f32, every_blocks: usize },
}

impl Program {
    fn label(self) -> String {
        match self {
            Self::Steady(hz) => format!("steady {hz:.0} Hz"),
            Self::Bursts { hz, on_blocks } => {
                let ms = on_blocks as f32 * BLOCK as f32 / SR * 1000.0;
                format!("bursts {hz:.0} Hz / {ms:.0} ms")
            }
            Self::Decays { hz, every_blocks } => {
                let ms = every_blocks as f32 * BLOCK as f32 / SR * 1000.0;
                format!("decays {hz:.0} Hz / {ms:.0} ms")
            }
        }
    }

    fn sample(self, block: usize, k: usize, phase: &mut f32) -> f32 {
        let (hz, amp) = match self {
            Self::Steady(hz) => (hz, 1.0),
            Self::Bursts { hz, on_blocks } => {
                let on = (block / on_blocks).is_multiple_of(2);
                (hz, if on { 1.0 } else { 0.0 })
            }
            Self::Decays { hz, every_blocks } => {
                let since = (block % every_blocks) * BLOCK + k;
                let secs = since as f32 / SR;
                // A 120 ms time constant: a pluck rather than a pad.
                (hz, (-secs / 0.12).exp())
            }
        };
        *phase += std::f32::consts::TAU * hz / SR;
        if *phase > std::f32::consts::TAU {
            *phase -= std::f32::consts::TAU;
        }
        amp * phase.sin()
    }
}

struct Result {
    /// Peak-to-peak swing of the output envelope, in decibels.
    flutter_db: f32,
    /// Mean gain reduction over the settled window.
    mean_gr_db: f32,
}

fn measure(
    program: Program,
    level: f32,
    depth: f32,
    rate_hz: f32,
    release_ms: f32,
    thresh_db: f32,
) -> Result {
    let mut comp = Compressor::new(SR);
    comp.set_threshold_db(-24.0);
    comp.set_ratio(6.0);
    comp.set_knee_db(3.0);
    comp.set_times_ms(3.0, release_ms);
    comp.set_flutter(depth, rate_hz);
    comp.set_threshold_sweep_db(thresh_db);
    comp.prepare(SR);

    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let (mut ol, mut or_) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut phase = 0.0f32;

    // Long enough for several flutter cycles at the slowest rate measured.
    let blocks = 1400;
    let settle = 200;
    let mut env: Vec<f32> = Vec::new();
    let mut gr_total = 0.0f32;
    let mut gr_count = 0usize;

    for block in 0..blocks {
        for k in 0..BLOCK {
            l[k] = level * program.sample(block, k, &mut phase);
            r[k] = l[k];
        }
        comp.process(&l, &r, &mut ol, &mut or_);
        if block >= settle {
            // One envelope point per block: RMS of the block, which at this block size is
            // a 5.3 ms window and so tracks a flutter cycle without following the tone.
            let rms = (ol.iter().map(|v| v * v).sum::<f32>() / BLOCK as f32).sqrt();
            env.push(rms);
            gr_total += comp.gain_reduction_db();
            gr_count += 1;
        }
    }

    // The swing, as the spread between the quiet and loud ends of the settled envelope.
    // Percentiles rather than min and max: one burst edge should not become the answer.
    let mut sorted: Vec<f32> = env.iter().copied().filter(|v| *v > 1e-9).collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let flutter_db = if sorted.len() < 20 {
        0.0
    } else {
        let lo = sorted[sorted.len() / 10];
        let hi = sorted[sorted.len() * 9 / 10];
        20.0 * (hi / lo.max(1e-12)).log10()
    };

    Result {
        flutter_db,
        mean_gr_db: gr_total / gr_count.max(1) as f32,
    }
}

fn main() {
    println!("A compressor at -24 dB, 6:1, 3 ms attack. Flutter sweeps the release time.");
    println!("Flutter is the 10-90 spread of the output envelope in dB; the depth-0 row");
    println!("is the material's own movement, so only the difference is the compressor's.\n");

    let programs = [
        Program::Steady(220.0),
        Program::Steady(55.0),
        Program::Bursts {
            hz: 220.0,
            on_blocks: 8,
        },
        Program::Decays {
            hz: 220.0,
            every_blocks: 40,
        },
    ];

    println!(
        "    {:<24}  depth   flutter(dB)   mean GR(dB)   earned(dB)",
        "program"
    );
    for program in programs {
        let base = measure(program, 0.5, 0.0, 5.0, 150.0, 0.0);
        for depth in [0.0, 0.5, 1.0] {
            let r = measure(program, 0.5, depth, 5.0, 150.0, 0.0);
            println!(
                "    {:<24}  {depth:4.2}   {:9.2}   {:10.2}   {:9.2}",
                program.label(),
                r.flutter_db,
                r.mean_gr_db,
                r.flutter_db - base.flutter_db
            );
        }
        println!();
    }

    println!("Below the threshold there is no reduction, so there should be no flutter.");
    println!("The sweep is on the threshold here, that being the one that moves things:\n");
    println!("    level       sweep   flutter(dB)   mean GR(dB)");
    for level in [0.02, 0.06, 0.2, 0.6] {
        let r = measure(
            Program::Bursts {
                hz: 220.0,
                on_blocks: 8,
            },
            level,
            0.0,
            5.0,
            150.0,
            6.0,
        );
        println!(
            "    {level:5.2}    6.0 dB   {:9.2}   {:10.2}",
            r.flutter_db, r.mean_gr_db
        );
    }

    println!("\nThe same oscillator on the threshold instead, which moves the target");
    println!("rather than the speed it is approached at:\n");
    println!(
        "    {:<24}  sweep(dB)   flutter(dB)   mean GR(dB)   earned(dB)",
        "program"
    );
    for program in programs {
        let base = measure(program, 0.5, 0.0, 5.0, 150.0, 0.0);
        for sweep in [0.0, 3.0, 6.0, 12.0] {
            let r = measure(program, 0.5, 0.0, 5.0, 150.0, sweep);
            println!(
                "    {:<24}  {sweep:9.1}   {:9.2}   {:10.2}   {:9.2}",
                program.label(),
                r.flutter_db,
                r.mean_gr_db,
                r.flutter_db - base.flutter_db
            );
        }
        println!();
    }

    println!("\nRate and release, on the material that gave the most to work with:\n");
    println!("    rate(Hz)  release(ms)   flutter(dB)   mean GR(dB)");
    for rate in [0.5, 2.0, 5.0, 12.0] {
        for release in [40.0, 150.0, 600.0] {
            let r = measure(
                Program::Bursts {
                    hz: 220.0,
                    on_blocks: 8,
                },
                0.5,
                1.0,
                rate,
                release,
                0.0,
            );
            println!(
                "    {rate:8.1}  {release:11.0}   {:9.2}   {:10.2}",
                r.flutter_db, r.mean_gr_db
            );
        }
    }
}
