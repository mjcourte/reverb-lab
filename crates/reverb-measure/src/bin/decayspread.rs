//! R51: why a 2 s request measures long, and what the matrix has to do with it (nothing).
//!
//!     cargo run --release -p reverb-measure --bin decayspread
//!
//! Five readings, in the order that narrows the cause:
//!
//! 1. one line, no matrix at all, in-loop diffusion swept — the error is already here;
//! 2. the scatter x diffusion grid — scatter does nothing until diffusion is deep;
//! 3. the same band fitted over successive 10 dB windows — the loop has no single rate;
//! 4. the shipped density spine — what a player actually gets;
//! 5. the loop's pole radii — the mechanism, and why the mean is already right.

use reverb_core::{DenormalGuard, DensitySpine, Fdn};
use reverb_measure::analysis::{decay, decay_from_edc, octave_band, schroeder_edc};
use reverb_measure::ir::capture_ir;

const SR: f32 = 48_000.0;
const T60: f32 = 2.0;
const BANDS: [f32; 4] = [250.0, 500.0, 1_000.0, 2_000.0];

/// Damping is parked above the top band so the loop's low-pass cannot be mistaken for
/// the effect being chased; the last table puts it back where the plugin runs it.
const DAMPING_OFF_HZ: f32 = 20_000.0;

fn bare(damping: f32) -> Fdn {
    let mut rev = Fdn::new(SR);
    rev.set_t60(T60);
    rev.set_damping_hz(damping);
    rev.set_size(1.0);
    // The input diffusers sit outside the feedback loop, so they are held at zero
    // throughout: anything this tool sees is the loop's own doing.
    rev.set_input_diffusion(0.0);
    rev
}

fn network(lines: usize, scatter: f32, line_diffusion: f32, damping: f32) -> Fdn {
    let mut rev = bare(damping);
    rev.set_lines(lines);
    rev.set_scatter(scatter);
    rev.set_diffusion(line_diffusion);
    rev
}

fn bands_of(rev: &mut Fdn) -> Vec<(f32, f32)> {
    let _g = DenormalGuard::new();
    let ir = capture_ir(rev, SR, T60 * 3.0, 64);
    BANDS
        .iter()
        .map(|&c| {
            let edc = schroeder_edc(&octave_band(&ir.left, c, SR));
            match decay(&edc, SR) {
                Some(d) => (d.t60, d.r_squared),
                None => (f32::NAN, f32::NAN),
            }
        })
        .collect()
}

fn row(label: &str, rows: &[(f32, f32)]) {
    print!("{label:<26}");
    for (t60, r2) in rows {
        print!(
            "  {t60:>5.3} ({:>+5.1}%, r2 {r2:.3})",
            (t60 / T60 - 1.0) * 100.0
        );
    }
    println!();
}

fn header(title: &str) {
    println!("\n{title}");
    print!("{:<26}", "");
    for c in BANDS {
        print!("  {:>26}", format!("{c:.0} Hz"));
    }
    println!();
}

/// Fit one band over successive dB windows. A single decay rate gives the same slope
/// everywhere; a spread of rates reads steeper early and flatter late, and the late
/// windows converge on the slowest pole in the loop.
fn windows(label: &str, rev: &mut Fdn) {
    let _g = DenormalGuard::new();
    let ir = capture_ir(rev, SR, T60 * 6.0, 64);
    let edc = schroeder_edc(&octave_band(&ir.left, 500.0, SR));
    print!("{label:<26}");
    for (a, b) in [
        (-5.0, -15.0),
        (-15.0, -25.0),
        (-25.0, -35.0),
        (-35.0, -45.0),
        (-45.0, -55.0),
    ] {
        match decay_from_edc(&edc, SR, a, b) {
            Some(d) => print!("  {:>5.3} ({:>+5.1}%)", d.t60, (d.t60 / T60 - 1.0) * 100.0),
            None => print!("        --       "),
        }
    }
    println!();
}

fn main() {
    println!("R51: request {T60} s at {SR} Hz. Input diffusion 0; damping off except where said.");

    header("1. one line, no matrix at all, in-loop diffusion swept");
    for d in [0.0, 0.2, 0.4, 0.6, 0.65, 0.8] {
        let mut rev = network(1, 1.0, d, DAMPING_OFF_HZ);
        row(&format!("  diffusion {d:.2}"), &bands_of(&mut rev));
    }

    for &diff in &[0.0f32, 0.3, 0.6] {
        header(&format!(
            "2. 16 lines, in-loop diffusion {diff:.1}, scatter swept"
        ));
        for s in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let mut rev = network(16, s, diff, DAMPING_OFF_HZ);
            row(&format!("  scatter {s:.2}"), &bands_of(&mut rev));
        }
    }

    println!("\n3. 500 Hz band, T60 refitted over successive 10 dB windows");
    print!("{:<26}", "");
    for w in ["-5..-15", "-15..-25", "-25..-35", "-35..-45", "-45..-55"] {
        print!("  {w:>15}");
    }
    println!();
    for d in [0.0, 0.3, 0.65, 0.8] {
        let mut rev = network(1, 1.0, d, DAMPING_OFF_HZ);
        windows(&format!("  1 line, diffusion {d:.2}"), &mut rev);
    }
    for d in [0.0, 0.65] {
        for s in [0.0, 1.0] {
            let mut rev = network(16, s, d, DAMPING_OFF_HZ);
            windows(&format!("  16 lines, {s:.1}/{d:.2}"), &mut rev);
        }
    }

    header("4a. the shipped density spine, damping off");
    for density in [0.0, 0.2, 0.4, 0.6, 0.8, 1.0] {
        let spine = DensitySpine::new(density);
        let mut rev = bare(DAMPING_OFF_HZ);
        spine.apply_to(&mut rev);
        row(
            &format!(
                "  density {density:.1} (s {:.2}, d {:.2})",
                spine.scatter(),
                spine.line_diffusion()
            ),
            &bands_of(&mut rev),
        );
    }

    header("4b. the shipped density spine, damping 6 kHz");
    for density in [0.0, 0.4, 0.7, 1.0] {
        let spine = DensitySpine::new(density);
        let mut rev = bare(6_000.0);
        spine.apply_to(&mut rev);
        row(&format!("  density {density:.1}"), &bands_of(&mut rev));
    }

    println!("\n5. one line's pole radii, as the in-loop allpass coefficient opens.");
    println!("   The loop has one decay rate only at diffusion 0. The mean is the");
    println!("   calibrated one at every coefficient; the slowest pole is the bound the");
    println!("   late fit windows in table 3 climb toward.");
    poles(
        "scale model, four allpasses at 1/3, 1/7, 1/13, 1/19",
        89,
        &[31, 13, 7, 5],
    );
    poles("the same shape at twice the size", 179, &[61, 26, 14, 10]);
    poles(
        "the same shape at four times the size",
        359,
        &[120, 51, 28, 19],
    );
}

// ---------------------------------------------------------------------------------
// Where the spread comes from: the loop's poles.
// ---------------------------------------------------------------------------------

/// Complex arithmetic, by hand. Bringing in a dependency for twenty lines of f64 would
/// be the larger cost, and `realfft` is already the only one this crate has.
#[derive(Clone, Copy)]
struct C(f64, f64);

impl C {
    fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn sub(self, o: C) -> C {
        C(self.0 - o.0, self.1 - o.1)
    }
    fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C(
            (self.0 * o.0 + self.1 * o.1) / d,
            (self.1 * o.0 - self.0 * o.1) / d,
        )
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn powi(self, n: usize) -> C {
        let mut r = C(1.0, 0.0);
        for _ in 0..n {
            r = r.mul(self);
        }
        r
    }
    fn scale(self, s: f64) -> C {
        C(self.0 * s, self.1 * s)
    }
}

/// The characteristic polynomial of one line, in factored form.
///
/// A line is a delay of `l` samples, then a chain of Schroeder allpasses of delays `ms`
/// all at coefficient `g`, then the per-pass gain `gf`. Its poles are the zeros of
///
/// ```text
///     P(z) = z^l * prod_i (z^m_i - g)  -  gf * prod_i (1 - g z^m_i)
/// ```
///
/// which is degree `l + sum(ms)` with leading coefficient 1, and `P(0) = -gf`. **That
/// pair is the whole result of R51**: the product of the root magnitudes is `gf` exactly,
/// whatever `g` is and however many allpasses there are, so the geometric mean pole
/// radius is `gf^(1/loop)` — precisely what `feedback_gain` solves for. The calibration
/// is exact on the mean and says nothing about the spread, and `g` opens the spread.
fn characteristic(z: C, l: usize, ms: &[usize], g: f64, gf: f64) -> C {
    let mut delayed = z.powi(l);
    let mut reflected = C(1.0, 0.0);
    for &m in ms {
        let zm = z.powi(m);
        delayed = delayed.mul(zm.sub(C(g, 0.0)));
        reflected = reflected.mul(C(1.0, 0.0).sub(zm.scale(g)));
    }
    delayed.sub(reflected.scale(gf))
}

/// Every pole radius of that loop, ascending. Durand-Kerner from a circle at the
/// geometric mean, which is where they all are when `g` is zero.
fn pole_radii(l: usize, ms: &[usize], g: f64, gf: f64) -> Vec<f64> {
    let n = l + ms.iter().sum::<usize>();
    let r0 = gf.powf(1.0 / n as f64);
    // The 0.37 is an offset off the real axis: started on a root of unity, a conjugate
    // pair of guesses can stay symmetric and never separate.
    let mut z: Vec<C> = (0..n)
        .map(|k| {
            let th = std::f64::consts::TAU * (k as f64 + 0.37) / n as f64;
            C(r0 * th.cos(), r0 * th.sin())
        })
        .collect();
    for _ in 0..20_000 {
        let mut moved = 0.0f64;
        for i in 0..n {
            let mut denom = C(1.0, 0.0);
            for j in 0..n {
                if i != j {
                    denom = denom.mul(z[i].sub(z[j]));
                }
            }
            let step = characteristic(z[i], l, ms, g, gf).div(denom);
            z[i] = z[i].sub(step);
            moved = moved.max(step.abs());
        }
        if moved < 1e-16 {
            break;
        }
    }
    let mut r: Vec<f64> = z.iter().map(|z| z.abs()).collect();
    r.sort_by(|a, b| a.partial_cmp(b).unwrap());
    r
}

/// The T60 a single pole of this radius would give on its own.
fn t60_of(radius: f64) -> f64 {
    -3.0 / (radius.log10() * SR as f64)
}

/// One line's pole radii as the allpass coefficient opens.
///
/// Durand-Kerner is O(n^2) an iteration and the roots here sit in a ring a few parts in
/// 10^5 wide, so this is run on a **scale model**: the shipped line at 48 kHz is some
/// 1500 samples and would not converge usefully. The model is fair because the spread
/// turns out to be scale-invariant — the last two rows below are the same shape at twice
/// and four times the size, and every figure holds to about a per cent. What sets the
/// spread is the allpass coefficient and the chain's fractions, not the loop's length,
/// which is why no choice of `size` or delay length escapes it.
fn poles(label: &str, l: usize, ms: &[usize]) {
    let n = l + ms.iter().sum::<usize>();
    let gf = 10f64.powf(-3.0 * n as f64 / (T60 as f64 * SR as f64));
    println!("\n{label}: delay {l}, allpasses {ms:?}, loop {n} samples");
    println!(
        "{:<10} {:>12} {:>12} {:>12} {:>10} {:>10} {:>10}",
        "diffusion", "gmean r", "min r", "max r", "T60 mean", "T60 fast", "T60 slow"
    );
    for g in [0.0, 0.2, 0.4, 0.6, 0.65, 0.8] {
        let r = pole_radii(l, ms, g, gf);
        let gmean = (r.iter().map(|x| x.ln()).sum::<f64>() / r.len() as f64).exp();
        println!(
            "{g:<10.2} {gmean:>12.7} {:>12.7} {:>12.7} {:>10.3} {:>10.3} {:>10.3}",
            r[0],
            r[r.len() - 1],
            t60_of(gmean),
            t60_of(r[0]),
            t60_of(r[r.len() - 1])
        );
    }
}
