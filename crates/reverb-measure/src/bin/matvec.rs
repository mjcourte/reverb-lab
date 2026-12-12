//! Is the mixer's matrix-vector product worth a library? (the R13 item)
//!
//! `Mixer::apply` is a dense `y = A x` over up to 16 lines, run once per sample, so at 16
//! lines it is 256 multiply-adds, and the obvious candidate for `glam` or hand-written
//! SIMD. It turned out to be 11 % of the network rather than the third it looked like,
//! which the P1 appendix at the bottom measures properly.
//!
//! Before reaching for either, this measures the variant that needs no dependency at all.
//! The loop bound in `apply` is `self.n`, a runtime value, which is exactly what stops
//! LLVM unrolling and vectorising the inner product. The matrix is padded with the
//! identity outside the active lines, not with zeros, so a loop fixed at 16 computes the
//! same answer for the lines that matter and copies the rest — which costs arithmetic at
//! small line counts and might still win by being vectorisable.

use std::hint::black_box;
use std::time::Instant;

use reverb_core::mixer::{Mixer, Topology, MAX_LINES};
use reverb_core::{DensitySpine, Fdn, Reverb, DIFFUSERS_PER_LINE};

type Matrix = [[f32; MAX_LINES]; MAX_LINES];

/// What the mixer does today: both bounds runtime values.
#[inline(never)]
fn dynamic(a: &Matrix, n: usize, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
    for i in 0..n {
        let row = &a[i];
        let mut acc = 0.0;
        for j in 0..n {
            acc += row[j] * x[j];
        }
        y[i] = acc;
    }
}

/// Both bounds compile-time constants. Correct for the active lines because the padding
/// is the identity; `y[n..]` comes back as `x[n..]` rather than untouched.
#[inline(never)]
fn fixed(a: &Matrix, _n: usize, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
    for i in 0..MAX_LINES {
        let row = &a[i];
        let mut acc = 0.0;
        for j in 0..MAX_LINES {
            acc += row[j] * x[j];
        }
        y[i] = acc;
    }
}

/// Fixed rows, runtime columns: isolates which of the two bounds is the one that matters.
#[inline(never)]
fn fixed_rows_only(a: &Matrix, n: usize, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
    for i in 0..MAX_LINES {
        let row = &a[i];
        let mut acc = 0.0;
        for j in 0..n {
            acc += row[j] * x[j];
        }
        y[i] = acc;
    }
}

/// Four independent accumulators over fixed 4-wide chunks, which is the shape a compiler
/// wants in order to use one SIMD register per chunk and not serialise the adds.
#[inline(never)]
fn chunked(a: &Matrix, _n: usize, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
    for i in 0..MAX_LINES {
        let row = &a[i];
        let mut acc = [0.0f32; 4];
        for c in 0..MAX_LINES / 4 {
            let b = c * 4;
            acc[0] += row[b] * x[b];
            acc[1] += row[b + 1] * x[b + 1];
            acc[2] += row[b + 2] * x[b + 2];
            acc[3] += row[b + 3] * x[b + 3];
        }
        y[i] = (acc[0] + acc[1]) + (acc[2] + acc[3]);
    }
}

/// Both bounds compile-time constants, but at the *actual* line count rather than always
/// 16. Since R11 the line count is a power of two, so five instantiations cover
/// everything the network can be set to.
#[inline(always)]
fn apply_const<const N: usize>(a: &Matrix, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
    for i in 0..N {
        let row = &a[i];
        let mut acc = 0.0;
        for j in 0..N {
            acc += row[j] * x[j];
        }
        y[i] = acc;
    }
}

/// One branch a sample, then a loop the compiler can see the shape of.
#[inline(never)]
fn dispatched(a: &Matrix, n: usize, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
    match n {
        16 => apply_const::<16>(a, x, y),
        8 => apply_const::<8>(a, x, y),
        4 => apply_const::<4>(a, x, y),
        2 => apply_const::<2>(a, x, y),
        1 => apply_const::<1>(a, x, y),
        // Nothing can reach this since R11, but a silent wrong answer would be worse
        // than a slow right one.
        _ => dynamic(a, n, x, y),
    }
}

type Variant = fn(&Matrix, usize, &[f32; MAX_LINES], &mut [f32; MAX_LINES]);

fn time(f: Variant, a: &Matrix, n: usize, iters: usize) -> f64 {
    let mut x = [0.0f32; MAX_LINES];
    for (k, v) in x.iter_mut().enumerate() {
        *v = 0.1 + k as f32 * 0.01;
    }
    let mut y = [0.0f32; MAX_LINES];

    for _ in 0..iters / 10 {
        f(a, n, &x, &mut y);
        black_box(&y);
    }
    let start = Instant::now();
    for _ in 0..iters {
        f(black_box(a), black_box(n), black_box(&x), &mut y);
        black_box(&y);
    }
    let elapsed = start.elapsed().as_secs_f64();
    elapsed * 1e9 / iters as f64
}

/// Confirm a variant agrees with the current one over the lines that are in use.
fn agrees(f: Variant, a: &Matrix, n: usize) -> f32 {
    let mut x = [0.0f32; MAX_LINES];
    for (k, v) in x.iter_mut().enumerate() {
        *v = 0.3 + k as f32 * 0.07;
    }
    let mut want = [0.0f32; MAX_LINES];
    let mut got = [0.0f32; MAX_LINES];
    dynamic(a, n, &x, &mut want);
    f(a, n, &x, &mut got);
    (0..n).map(|i| (want[i] - got[i]).abs()).fold(0.0, f32::max)
}

/// The network's cost at a given line count and size.
///
/// `size` scales every line's delay, so it changes how much memory the network walks
/// without changing a single arithmetic operation. That is the experiment that decides
/// P1: if the cost per sample rises with size alone, the loop is waiting on memory and
/// vectorising the arithmetic cannot help it.
fn network_cost_at(lines: usize, size: f32) -> f64 {
    let mut rev = Fdn::new(48_000.0);
    let mut spine = DensitySpine::new(1.0);
    spine.set_max_lines(lines);
    spine.apply_to(&mut rev);
    rev.set_t60(2.0);
    rev.set_size(size);
    rev.prepare(48_000.0, 512);
    let block = 512usize;
    let (il, ir) = (vec![0.01f32; block], vec![0.01f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    for _ in 0..400 {
        rev.process(&il, &ir, &mut ol, &mut or_);
    }
    let blocks = 4_000;
    let start = Instant::now();
    for _ in 0..blocks {
        rev.process(&il, &ir, &mut ol, &mut or_);
    }
    start.elapsed().as_secs_f64() / (blocks * block) as f64 * 1e9
}

/// The whole network's cost per sample, for the P1 question.
fn network_cost(lines: usize) -> f64 {
    let mut rev = Fdn::new(48_000.0);
    let mut spine = DensitySpine::new(1.0);
    spine.set_max_lines(lines);
    spine.apply_to(&mut rev);
    rev.set_t60(2.0);
    rev.prepare(48_000.0, 512);
    let block = 512usize;
    let (il, ir) = (vec![0.01f32; block], vec![0.01f32; block]);
    let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
    for _ in 0..200 {
        rev.process(&il, &ir, &mut ol, &mut or_);
    }
    let blocks = 4_000;
    let start = Instant::now();
    for _ in 0..blocks {
        rev.process(&il, &ir, &mut ol, &mut or_);
    }
    start.elapsed().as_secs_f64() / (blocks * block) as f64 * 1e9
}

/// How the matvec alone scales, for comparison with the network.
fn matvec_cost(lines: usize) -> f64 {
    let mut m = Mixer::new(lines);
    m.set_topology(Topology::Scatter);
    m.set_scatter(1.0);
    let a = *m.matrix();
    time(dispatched, &a, lines, 2_000_000)
}

fn main() {
    let iters = 2_000_000;
    println!("mixer matvec, {iters} iterations per figure, ns per call\n");

    let variants: [(&str, Variant); 5] = [
        ("dynamic (today)", dynamic),
        ("fixed 16x16", fixed),
        ("fixed rows only", fixed_rows_only),
        ("chunked 4-wide", chunked),
        ("dispatched const", dispatched),
    ];

    println!("  lines    dynamic    fixed    fixed rows    chunked    dispatched");
    println!("  -----    -------    -----    ----------    -------    ----------");
    for n in [4usize, 8, 16] {
        let mut m = Mixer::new(n);
        m.set_topology(Topology::Scatter);
        m.set_scatter(1.0);
        let a = *m.matrix();

        print!("  {n:>5}  ");
        for (_, f) in variants {
            let err = agrees(f, &a, n);
            assert!(err < 1e-5, "a variant disagreed by {err}");
            print!("  {:>9.2}", time(f, &a, n, iters));
        }
        println!();
    }

    println!("\n  Every variant agrees with the current one to within 1e-5 over the");
    println!("  active lines, which is checked before each figure is taken.");

    // What this is worth against the whole network: the FDN at 16 lines was measured at
    // 252 to 341 ns a sample over the R16 sweep.
    let mut m = Mixer::new(MAX_LINES);
    m.set_topology(Topology::Scatter);
    m.set_scatter(1.0);
    let a = *m.matrix();
    let now = time(dynamic, &a, MAX_LINES, iters);
    let best = [fixed, fixed_rows_only, chunked, dispatched]
        .into_iter()
        .map(|f| time(f, &a, MAX_LINES, iters))
        .fold(f64::INFINITY, f64::min);
    println!(
        "\n  At 16 lines the matvec is {now:.1} ns of a sample; the best variant here is\n  \
         {best:.1} ns, so the whole change is worth {:.1} ns a sample.",
        now - best
    );
    println!(
        "  Against an FDN measured at 252-341 ns a sample, that is {:.1} to {:.1} %.",
        (now - best) / 341.0 * 100.0,
        (now - best) / 252.0 * 100.0
    );

    appendix();
}

/// The P1 question, rolled in here because it is the same investigation: is the rest of
/// the network worth a SIMD rewrite now that the matrix is no longer the biggest part?
///
/// P1 proposed a block-transpose. That pattern vectorises across *time*, which an FDN
/// cannot do: it is a feedback network, so sample k+1 is not available until sample k has
/// been mixed and written back. The parallelism that does exist is across *lines*, which
/// is what the matrix dispatch above just exploited.
///
/// What is left is per-line work — an interpolated delay read, a damping low-pass, a low
/// shelf, four diffusing allpasses and a write, times the line count. That is SIMD-able
/// four or eight lines at a time, but only after the layout changes from each line owning
/// its filters to each filter owning an array over lines. The figures below are what that
/// refactor would be competing for.
fn appendix() {
    println!("\n\n  P1: where the rest of the network's time goes");
    println!("  (built with DIFFUSERS_PER_LINE = {DIFFUSERS_PER_LINE})\n");
    println!("  lines    network    matvec    matvec %    per line    per line/n");
    println!("  -----    -------    ------    --------    --------    ----------");
    for n in [1usize, 2, 4, 8, 16] {
        let net = network_cost(n);
        let mv = matvec_cost(n);
        let rest = net - mv;
        println!(
            "  {n:>5}    {net:>6.1} ns   {mv:>6.1} ns   {:>7.1} %   {rest:>6.1} ns   {:>8.2} ns",
            mv / net * 100.0,
            rest / n as f64
        );
    }
    println!("\n  Same arithmetic, more memory: size scales every delay without");
    println!("  changing an operation count.\n");
    println!("  size    16 lines    vs smallest");
    println!("  ----    --------    -----------");
    let base = network_cost_at(16, 0.25);
    for size in [0.25f32, 0.5, 1.0, 1.5, 2.0] {
        let c = network_cost_at(16, size);
        println!("  {size:>4.2}    {c:>6.1} ns    {:>10.2}x", c / base);
    }

    println!("\n  Fitting the three columns: about 29 ns fixed (the input diffuser chain,");
    println!("  which no line count divides), 16 ns a line, and the matvec on top. So");
    println!("  per-line work is roughly 80 % of the network and the matrix is 11 %.");
    println!("\n  Eight times the memory costs about a tenth more, run to run, so this is");
    println!("  not memory-bound. Every read and write head advances one sample per sample, which makes these 16");
    println!("  linear streams -- the pattern hardware prefetchers are built for. What is");
    println!("  left is dependency-chain latency: a delay read, a damping pole, a shelf");
    println!("  and four allpasses in series, each waiting on the one before.");
    println!("\n  That is the case SIMD across lines is good at, because the chains are");
    println!("  serial within a line and independent between lines, so four lanes carry");
    println!("  four chains and the latency is paid once instead of four times. It needs");
    println!("  the per-line state turned inside out -- one array per filter over lines");
    println!("  rather than one filter per line -- and the delay buffers interleaved so a");
    println!("  lane's samples are contiguous. A big change, for 1.5 % of a core becoming");
    println!("  perhaps 1 %.");
}
