//! Exploration: what else lives in O(n) besides scatter and ping-pong?

/// Sign of a permutation = determinant of its matrix. For a permutation with `m` disjoint
/// cycles over `n` elements, the sign is `(-1)^(n-m)`.
fn permutation_sign(n: usize, shift: usize) -> i32 {
    let cycles = gcd(shift, n);
    if (n - cycles).is_multiple_of(2) {
        1
    } else {
        -1
    }
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Determinant by Gaussian elimination, to check the formula numerically rather than
/// trusting it.
fn determinant(m: &[Vec<f32>]) -> f32 {
    let n = m.len();
    let mut a: Vec<Vec<f64>> = m
        .iter()
        .map(|r| r.iter().map(|&v| v as f64).collect())
        .collect();
    let mut det = 1.0f64;
    for col in 0..n {
        let mut pivot = col;
        for row in col..n {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if a[pivot][col].abs() < 1e-12 {
            return 0.0;
        }
        if pivot != col {
            a.swap(pivot, col);
            det = -det;
        }
        det *= a[col][col];
        for row in (col + 1)..n {
            let f = a[row][col] / a[col][col];
            // Two borrows of one matrix, so split at the row being eliminated; `col`
            // is always below it.
            let (upper, lower) = a.split_at_mut(row);
            for (v, p) in lower[0].iter_mut().zip(upper[col].iter()).take(n).skip(col) {
                *v -= f * p;
            }
        }
    }
    det as f32
}

/// Shift-by-`k` permutation matrix.
fn shift_matrix(n: usize, shift: usize, flip_one_sign: bool) -> Vec<Vec<f32>> {
    let mut m = vec![vec![0.0f32; n]; n];
    for i in 0..n {
        m[(i + shift) % n][i] = 1.0;
    }
    if flip_one_sign {
        for v in m[0].iter_mut() {
            *v = -*v;
        }
    }
    m
}

/// How many lines can energy from line 0 reach, within `passes`?
fn reach(m: &[Vec<f32>], passes: usize) -> usize {
    let n = m.len();
    let mut state = vec![0.0f32; n];
    state[0] = 1.0;
    let mut touched = vec![false; n];
    touched[0] = true;
    for _ in 0..passes {
        let mut next = vec![0.0f32; n];
        for i in 0..n {
            for j in 0..n {
                next[i] += m[i][j] * state[j];
            }
        }
        for i in 0..n {
            if next[i].abs() > 1e-6 {
                touched[i] = true;
            }
        }
        state = next;
    }
    touched.iter().filter(|&&t| t).count()
}

fn main() {
    println!("Permutation topologies on n lines: shift by k.\n");
    println!("A permutation is continuously reachable from the identity while staying");
    println!("orthogonal if and only if its determinant is +1. det = -1 means it sits in the");
    println!("other component of O(n) and no energy-preserving path exists.\n");

    for n in [2usize, 4, 8, 16] {
        println!("  n = {n}");
        println!("    k   cycles  cycle len   det (formula / measured)   reach in n passes   continuous?");
        for k in 1..n {
            let cycles = gcd(k, n);
            let formula = permutation_sign(n, k);
            let measured = determinant(&shift_matrix(n, k, false));
            let r = reach(&shift_matrix(n, k, false), n);
            println!(
                "    {k:<3} {cycles:^7} {:^10}   {:^4} / {:^+7.1}            {r:^12}        {}",
                n / cycles,
                formula,
                measured,
                if formula > 0 {
                    "yes"
                } else {
                    "NO — mode only"
                }
            );
        }
        // What one sign flip does.
        let flipped = determinant(&shift_matrix(n, 1, true));
        println!(
            "    shift 1 with one row negated: det {flipped:+.1}  ->  {}",
            if flipped > 0.0 {
                "continuous!"
            } else {
                "still a mode"
            }
        );
        println!();
    }

    ring_tap_structure();
    rings_vs_density();
}

/// Uniform versus focused injection into the ring.
fn ring_tap_structure() {
    use dsp_core::{DensitySpine, Fdn, Topology};

    let sr = 48_000.0;
    let build = |focus: f32| {
        let mut rev = Fdn::new(sr);
        rev.set_lines(4);
        rev.set_t60(3.0);
        rev.set_damping_hz(18_000.0);
        DensitySpine::new(0.0).apply_to(&mut rev);
        rev.set_lines(4);
        rev.set_input_diffusion(0.0);
        rev.set_topology(Topology::PingPong);
        rev.set_input_focus(focus);
        rev
    };

    // Loop lengths, not bare delays: a hop round the ring costs the line's delay and its
    // diffuser chain, and the chain is travelled even at zero diffusion
    // (`dsp-core/src/primitives/allpass/README.md`). The
    // two were the same number while a zero-gain chain was bypassed, so this printed a
    // prediction that agreed with the measurement for a reason that has since changed.
    let delays: Vec<f32> = build(0.0).loop_lengths().to_vec();
    println!("\n\nRing topology, 4 lines, no diffusion.");
    println!(
        "Line delays: {:?} ms",
        delays
            .iter()
            .map(|d| (d / sr * 1e4).round() / 10.0)
            .collect::<Vec<_>>()
    );

    let taps = |focus: f32| -> Vec<(f32, f32)> {
        let mut rev = build(focus);
        let ir = dsp_measure::capture_ir(&mut rev, sr, 0.6, 64);
        let peak = ir.left.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        let mut out = Vec::new();
        let mut last = 0usize;
        for (n, &v) in ir.left.iter().enumerate() {
            if v.abs() > peak * 0.1 && n > last + 96 {
                out.push((n as f32 / sr * 1e3, v.abs() / peak));
                last = n;
            }
        }
        out
    };

    let mut cumulative = Vec::new();
    let mut running = 0.0;
    for d in &delays {
        running += d;
        cumulative.push(running / sr * 1e3);
    }
    println!(
        "\nCumulative sums, where a circulating delay should place its taps: {:?} ms",
        cumulative
            .iter()
            .map(|m| (m * 10.0).round() / 10.0)
            .collect::<Vec<_>>()
    );

    for (label, focus) in [
        ("Input Focus 0 (uniform)", 0.0),
        ("Input Focus 1 (one line)", 1.0),
    ] {
        println!("\n  {label}");
        for (ms, a) in taps(focus).iter().take(9) {
            let marker = if cumulative.iter().any(|c| (c - ms).abs() < 1.0) {
                "  <- circulating"
            } else {
                ""
            };
            println!("    {ms:6.1} ms   {a:.3}{marker}");
        }
    }
    println!("\n  Uniform injection strikes every line at once, so each line's own delay");
    println!("  sounds and the circulating taps are buried among them. Focused injection");
    println!("  leaves only the cumulative sums: a pattern that rotates around the field");
    println!("  and repeats once per lap.");
}

/// The prediction the backlog recorded: more rings means fewer distinct paths, so the
/// tail should be less dense and mix more slowly at the same line count.
fn rings_vs_density() {
    use dsp_core::{DensitySpine, Fdn, StereoProcessor, Topology};
    use dsp_measure::{capture_ir, echo_density, mean_density, mixing_time_secs};

    let sr = 48_000.0;
    println!("\n\nSixteen lines, equal decay, split into independent rings.");
    // The prediction below is printed because it is wrong, and because it is the sort of
    // wrong that gets re-derived from first principles every time somebody looks at the
    // matrix. Measured, density, mixing time and T60 come out flat across every ring
    // count. The one figure that moves is L/R correlation, and only at sixteen rings,
    // where it reaches +1.000: sixteen rings of one line each is sixteen independent
    // delays, so there is nothing left to decorrelate the channels. Under uniform
    // injection every line is struck at once and its own delay sounds, which buries the
    // circulating pattern the ring count is supposed to produce: the topology does not
    // become audible until Input Focus is up, which is why the Reverb front end ships
    // neither and the Lab keeps both.
    println!("Prediction: more rings -> fewer paths -> lower density, slower mixing.");
    println!(
        "Measured: flat. Only 16 rings moves anything, and what it moves is width.
"
    );
    println!(
        "  groups  lines/ring   NED 30-100ms  100-300ms  300-800ms    mixing    T60    L/R corr"
    );

    for groups in [1usize, 2, 4, 8, 16] {
        let mut rev = Fdn::new(sr);
        DensitySpine::new(0.85).apply_to(&mut rev);
        rev.set_lines(16);
        rev.set_t60(2.0);
        rev.set_damping_hz(8_000.0);
        rev.set_topology(Topology::Rings { groups });
        rev.prepare(sr, 512);

        let ir = capture_ir(&mut rev, sr, 4.0, 256);
        let profile = echo_density(&ir.left, sr, 20.0, 5.0);
        let early = mean_density(&profile, 0.030, 0.100);
        let mid = mean_density(&profile, 0.100, 0.300);
        let late = mean_density(&profile, 0.300, 0.800);
        let mix = mixing_time_secs(&profile);
        let edc = dsp_measure::schroeder_edc(&ir.left);
        let t60 = dsp_measure::decay(&edc, sr).map(|d| d.t60).unwrap_or(0.0);

        // Echo density turned out flat across group counts, so measure the thing the
        // groups actually change: how alike the two output channels are. Independent
        // rings land on different pan positions, so they should decorrelate.
        let from = (0.3 * sr) as usize;
        let (mut num, mut el, mut er) = (0.0f64, 0.0f64, 0.0f64);
        for k in from..ir.left.len() {
            let (l, r) = (ir.left[k] as f64, ir.right[k] as f64);
            num += l * r;
            el += l * l;
            er += r * r;
        }
        let corr = if el > 0.0 && er > 0.0 {
            num / (el * er).sqrt()
        } else {
            1.0
        };

        let fmt = |v: Option<f32>| v.map(|x| format!("{x:.3}")).unwrap_or("  -  ".into());
        let mixs = mix
            .map(|m| format!("{:.0}ms", m * 1e3))
            .unwrap_or("  -  ".into());
        println!(
            "  {groups:>6}  {:>10}      {:>8}  {:>9}  {:>9}  {mixs:>8}  {t60:5.2}  {corr:+6.3}",
            16 / groups,
            fmt(early),
            fmt(mid),
            fmt(late)
        );
    }
    println!("\n  16 groups of one line is the degenerate case: every line feeds only");
    println!("  itself, so the network is sixteen parallel combs with no mixing at all.");
}
