//! Onset: how a response arrives, before anything about how it leaves.
//!
//! A tail that starts at its loudest and one that swells into it can share every decay and
//! density figure, and sound nothing alike behind a note.

/// Length of the envelope the peak and the rise are read from, in milliseconds.
const ENVELOPE_MS: f32 = 20.0;

/// How far below the peak sample the first arrival may sit, in dB.
const ARRIVAL_DB: f32 = -40.0;

/// How far below the envelope's peak counts as having risen, in dB.
const RISEN_DB: f32 = -3.0;

/// When a response arrives and fills, every time in seconds from the start of the buffer.
#[derive(Clone, Copy, Debug)]
pub struct Onset {
    /// The first sample within 40 dB of the peak.
    pub arrival: f32,
    /// Where the short-window level first comes within 3 dB of its highest.
    pub risen: f32,
    /// Where the short-window level is highest.
    pub peak: f32,
    /// Where a tenth, a half and nine tenths of the energy have arrived.
    ///
    /// These move with the decay time as well as with the onset: a plain exponential has
    /// half its energy in by `0.05 * T60`. Read them against that.
    pub energy: [f32; 3],
}

/// Reads an [`Onset`], or `None` from silence.
pub fn onset(ir: &[f32], sample_rate: f32) -> Option<Onset> {
    let loudest = ir.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if loudest <= 0.0 {
        return None;
    }
    let floor = loudest * 10f32.powf(ARRIVAL_DB / 20.0);
    let arrival = ir.iter().position(|x| x.abs() >= floor)?;

    // Running energy, which gives both the quantiles and every window's level.
    let mut running = Vec::with_capacity(ir.len() + 1);
    running.push(0.0f64);
    let mut total = 0.0f64;
    for &x in ir {
        total += x as f64 * x as f64;
        running.push(total);
    }
    let window = ((ENVELOPE_MS * 1e-3 * sample_rate) as usize).clamp(1, ir.len());
    let level = |k: usize| running[k + window] - running[k];
    let windows = ir.len() - window + 1;
    let (mut at, mut highest) = (0, 0.0f64);
    for k in 0..windows {
        if level(k) > highest {
            (at, highest) = (k, level(k));
        }
    }
    let risen_at = highest * 10f64.powf(RISEN_DB as f64 / 10.0);
    let risen = (0..windows).find(|&k| level(k) >= risen_at).unwrap_or(at);

    let secs = |k: usize| k as f32 / sample_rate;
    let share = |q: f64| {
        secs(
            running
                .partition_point(|&e| e < q * total)
                .saturating_sub(1),
        )
    };
    Some(Onset {
        arrival: secs(arrival),
        risen: secs(risen + window / 2),
        peak: secs(at + window / 2),
        energy: [share(0.1), share(0.5), share(0.9)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diffuse_tail;

    const SR: f32 = 48_000.0;

    /// Late by a tenth of a second, then a plain decay, whose energy fills as
    /// `1 - exp(-6 ln 10 t / T60)`.
    #[test]
    fn a_late_plain_decay_arrives_on_time_and_fills_as_its_closed_form() {
        let t60 = 2.0f32;
        let mut ir = vec![0.0; (SR * 0.1) as usize];
        ir.extend(diffuse_tail(SR, 4.0, t60));
        let read = onset(&ir, SR).unwrap();
        assert!((read.arrival - 0.1).abs() < 0.001, "{read:?}");
        assert!(read.risen < 0.12, "{read:?}");
        for (share, at) in [0.1f32, 0.5, 0.9].iter().zip(read.energy) {
            let want = 0.1 - (1.0 - share).ln() * t60 / (6.0 * 10f32.ln());
            assert!((at - want).abs() < 0.01, "{share}: {at} against {want}");
        }
    }

    /// `t exp(-t / c)` in level is highest at `c`, long after its first arrival.
    #[test]
    fn a_swell_peaks_where_it_was_put() {
        let c = 0.4f32;
        let ir: Vec<f32> = diffuse_tail(SR, 4.0, 1e9)
            .iter()
            .enumerate()
            .map(|(k, x)| {
                let t = k as f32 / SR;
                x * t * (-t / c).exp()
            })
            .collect();
        let read = onset(&ir, SR).unwrap();
        assert!((read.peak - c).abs() < 0.12, "{read:?}");
        // `x exp(1 - x)` first passes 3 dB below its top at `x = 0.383`.
        assert!((read.risen - 0.383 * c).abs() < 0.03, "{read:?}");
        assert!(read.arrival < 0.05, "{read:?}");
    }

    #[test]
    fn silence_has_no_onset() {
        assert!(onset(&[0.0; 4_800], SR).is_none());
        assert!(onset(&[], SR).is_none());
    }
}
