//! What is the ~8 kHz burst in the Lo-Fi Digital tail? (Reported twice from dogfooding.)
//!
//! The first round of work on this assumed quantisation noise, measured the wrong thing
//! twice, and then found the sample-rate reducer's anti-alias filter was giving only
//! 4-6 dB of suppression. Replacing it with a 4th-order Butterworth bought 8.6-23 dB and
//! the noise is still there, so the remaining component is something else.
//!
//! Two candidates, both landing near the same frequency, which is why this needs a
//! spectrum rather than an argument. At the preset's downsample of 3.03 the decimated
//! Nyquist is `48000 / 3.03 / 2` = 7.9 kHz. That is both the highest frequency the
//! decimated path can carry *and* the corner the anti-alias filter is set to — and the
//! second section of a 4th-order Butterworth has a Q of 1.31, which peaks above unity
//! near that corner. A peak above unity inside a feedback loop is not a filter, it is an
//! oscillator.

use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::effects::stereo_delay::{Placement, StereoDelay};
use dsp_measure::SAMPLE_RATE as SR;
use realfft::RealFftPlanner;

fn render(amount: f32, secs: f32, burst_ms: f32) -> Vec<f32> {
    let mut d = StereoDelay::new(SR, 2.0);
    d.set_times_ms(250.0, 250.0);
    d.set_feedback(0.6);
    d.set_placement(Placement::InLoop);
    let spine = CharacterSpine::new(Flavour::Digital, amount);
    spine.apply_to(&mut d, 12_000.0);

    let block = 512usize;
    let total = (SR * secs) as usize;
    let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    let mut out = Vec::new();
    let mut k = 0usize;
    let mut phase = 0.0f32;
    while out.len() < total {
        for j in 0..block {
            // A short broadband-ish burst, then silence: the complaint is about what
            // happens in the gaps, so the gaps have to be real.
            let v = if k < (SR * burst_ms / 1000.0) as usize {
                phase += std::f32::consts::TAU * 440.0 / SR;
                phase.sin() * 0.8
            } else {
                0.0
            };
            l[j] = v;
            r[j] = v;
            k += 1;
        }
        d.process(&l, &r, &mut ol, &mut or_);
        out.extend_from_slice(&ol);
    }
    out
}

/// Peak frequency and level of a window, above `floor_hz`.
///
/// The first version of this took the global peak and dutifully reported 428 Hz at every
/// setting: the loudest thing in a decaying tail is the tail. The complaint is about
/// content a 6 kHz low-pass removes, so the search has to start above the signal.
fn peak(x: &[f32], floor_hz: f32) -> (f32, f32) {
    let len = x.len().next_power_of_two() / 2;
    let mut planner = RealFftPlanner::<f32>::new();
    let r2c = planner.plan_fft_forward(len);
    let mut input = r2c.make_input_vec();
    let mut spec = r2c.make_output_vec();
    for (i, slot) in input.iter_mut().enumerate().take(len) {
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos();
        *slot = x.get(i).copied().unwrap_or(0.0) * w;
    }
    r2c.process(&mut input, &mut spec).unwrap();
    let mut best = (0usize, 0.0f32);
    let first = (floor_hz * len as f32 / SR) as usize;
    for (i, c) in spec.iter().enumerate().skip(first.max(1)) {
        let m = c.re * c.re + c.im * c.im;
        if m > best.1 {
            best = (i, m);
        }
    }
    let hz = best.0 as f32 * SR / len as f32;
    let db = 10.0 * (best.1 / (len as f32 * len as f32 * 0.25) + 1e-30).log10();
    (hz, db)
}

fn main() {
    println!("\n  Lo-Fi Digital, 440 Hz burst then silence. The quiet window is between");
    println!("  repeats, where the complaint is. Predicted decimated Nyquist at the");
    println!("  preset's downsample of 3.03: {:.0} Hz.", SR / 3.03 / 2.0);
    println!("  Before the reconstruction filter went in, these read -108.2, -107.0,");
    println!("  -104.0 and -101.9 dB, with the peaks at 20859, 20467, 15404 and 11572 Hz");
    println!("  — the hold rate in every case.");
    println!("    amount   downsample   peak above 4 kHz   level(dB)   vs tail");
    for amount in [0.0f32, 0.4, 0.6, 0.8, 1.0] {
        let down = 4.0f32.powf(amount);
        let out = render(amount, 3.0, 40.0);
        // A gap: after the burst has passed and before the next repeat lands.
        let from = (SR * 1.60) as usize;
        let to = (SR * 1.78) as usize;
        let (hz, db) = peak(&out[from..to], 4_000.0);
        let (_, low) = peak(&out[from..to], 0.0);
        println!(
            "    {amount:5.1}   {down:9.2}   {hz:15.0} Hz   {db:8.1}   {:8.1}",
            db - low
        );
    }

    println!("\n  Is it tracking the decimated Nyquist? If it is the fold point or the");
    println!("  filter corner, the peak moves with the downsample factor.");
    println!("    downsample   predicted Nyquist   measured peak");
    for down in [2.0f32, 3.03, 4.0, 6.0] {
        let amount = down.log(4.0);
        let out = render(amount, 3.0, 40.0);
        let from = (SR * 1.60) as usize;
        let to = (SR * 1.78) as usize;
        let (hz, _) = peak(&out[from..to], 4_000.0);
        println!("    {down:10.2}   {:17.0}   {hz:13.0}", SR / down / 2.0);
    }
    println!();
}
