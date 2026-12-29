//! Ringing: a few modes standing out from their neighbours in the late tail.
//!
//! Narrow filters (Q 30, cascaded, roughly a thirtieth of an octave), late-tail energy per
//! band, then the damping filter's smooth tilt divided out with a running median. What is
//! left is peakiness, and its spread is the number that matters. Resolution has to come from
//! the filter's bandwidth and not from the step between centres (`../../DEAD-ENDS.md`).
//!
//! One capture is one draw of where the modes fall, so a small difference between two is
//! not an effect (`--bin ringing`).

use dsp_core::Biquad;

const Q: f32 = 30.0;
/// Where the late tail is read from, in seconds after the impulse.
pub const TAIL_FROM: f32 = 0.30;
/// Where it is read to.
pub const TAIL_TO: f32 = 1.50;
/// Half-width of the running median used to remove the damping tilt, in bands.
const TREND: usize = 6;

fn centres() -> Vec<f32> {
    let mut v = Vec::new();
    let mut f = 300.0f32;
    while f <= 4_000.0 {
        v.push(f);
        f *= 2f32.powf(1.0 / 24.0);
    }
    v
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Per-band late energy, with the smooth tilt removed.
///
/// Returns (coefficient of variation, worst single peak), both as percentages.
pub fn peakiness(ir: &[f32], sr: f32) -> (f32, f32) {
    let (from, to) = ((TAIL_FROM * sr) as usize, (TAIL_TO * sr) as usize);
    let energies: Vec<f32> = centres()
        .iter()
        .map(|&c| {
            let mut a = Biquad::bandpass(c, Q, sr);
            let mut b = Biquad::bandpass(c, Q, sr);
            let mut e = 0.0f32;
            for (n, &x) in ir.iter().enumerate() {
                let y = b.process(a.process(x));
                if n >= from && n < to.min(ir.len()) {
                    e += y * y;
                }
            }
            e.max(1e-30)
        })
        .collect();

    // Divide out the damping tilt: a reverb is meant to be darker up top, and that is
    // not ringing. Only the departure from the local trend is.
    let mut residual = Vec::new();
    for i in 0..energies.len() {
        let lo = i.saturating_sub(TREND);
        let hi = (i + TREND + 1).min(energies.len());
        let trend = median(energies[lo..hi].to_vec());
        residual.push(energies[i] / trend);
    }
    let mean = residual.iter().sum::<f32>() / residual.len() as f32;
    let var = residual
        .iter()
        .map(|r| (r - mean) * (r - mean))
        .sum::<f32>()
        / residual.len() as f32;
    let worst = residual.iter().fold(0.0f32, |m, &r| m.max(r));
    (var.sqrt() / mean * 100.0, worst * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diffuse_tail;

    const SR: f32 = 48_000.0;

    /// One mode added to a diffuse tail stands out, and stands out more when it is louder.
    #[test]
    fn a_mode_left_ringing_in_a_diffuse_tail_is_found() {
        let tail = diffuse_tail(SR, 2.0, 2.2);
        let with_mode = |level: f32| -> (f32, f32) {
            let rung: Vec<f32> = tail
                .iter()
                .enumerate()
                .map(|(k, x)| x + level * (std::f32::consts::TAU * 1_200.0 * k as f32 / SR).sin())
                .collect();
            peakiness(&rung, SR)
        };
        let (none, quiet, loud) = (with_mode(0.0), with_mode(0.05), with_mode(0.2));
        assert!(quiet.0 > none.0 * 1.5, "{} against {}", quiet.0, none.0);
        assert!(loud.0 > quiet.0 && loud.1 > quiet.1);
    }
}
