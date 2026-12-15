//! The feedback matrix `A`.
//!
//! The only part of the network where unconstrained control costs the losslessness
//! guarantee, so it is generated from two parameters rather than exposed element-wise.
//! See ADR-0001 through 0004 for the reasoning trimmed from this header.
//!
//! # Why a dense matrix
//!
//! A butterfly is the cheap way to build a Hadamard mix but covers only power-of-two
//! counts, and `Mixer::new` takes any count up to [`MAX_LINES`] — 6, 10, 12 and 14 are
//! tested. R11 narrowed what the *plugin* offers to powers of two, so a butterfly would
//! now cover every count a user can select, but not the API. The deciding reason is
//! anyway that scatter is continuous: a butterfly gives one fixed mix, not a path from
//! the identity to a uniform one.
//!
//! # What scatter does
//!
//! Measured, in the terms the other continuum controls use: normalised echo density over
//! the three windows, mixing time, and decay per octave band. 16 lines, 48 kHz, size 1.0,
//! damping 9 kHz, a 2.0 s request, modulation off.
//!
//! **It is the delay-to-reverb axis, and that is its whole job.** With the diffusers off,
//! scatter alone carries the tail from a row of taps to noise:
//!
//! ```text
//!  scatter    0.00   0.20   0.30   0.50   0.70   1.00
//!  NED late   0.18   0.30   0.63   0.90   0.95   0.97
//!  mix time      -      -  528ms  468ms  398ms  412ms
//! ```
//!
//! Below about 0.2 there is no mixing time to measure: the tail never becomes diffuse.
//! From 0.7 up the mixing time is flat, to the resolution of the measurement.
//!
//! **Two things the geodesic picture does not tell you.**
//!
//! *Echo density still reverses when lines are scarce.* `BEST_ANGLE` puts the matrix's
//! own mixing at its maximum at full scatter for every line count (ADR-0026), and at 16
//! lines echo density follows it all the way up, as the table above shows. At 4 lines it
//! does not: it peaks at 0.44 near 0.70 and falls to 0.31. The matrix is most mixed at
//! the top and the tail is not, because echo density depends on the delay lengths as
//! well as on the matrix, and those two objectives part company once the lines are few
//! — which is why `BEST_ANGLE` is measured against the matrix, the thing it controls.
//!
//! The cost is much smaller than it was. Full scatter at 4 lines read 0.09 against a
//! 0.44 peak before ADR-0026 and reads 0.31 now, with an identity at 0.06. And no
//! setting makes four lines diffuse: the peak itself is 0.44. The spine never asks for
//! this corner, being at 16 lines by the time scatter is full, but the line count is a
//! user parameter and capping it at 4 reaches it.
//!
//! *Decay is not independent of scatter.* With the spine's diffusion, every band shortens
//! as scatter rises, by 12 % to 21 %:
//!
//! ```text
//!  scatter     125Hz  500Hz  1kHz   4kHz   8kHz
//!  0.00         2.61   2.41   2.50   2.03   1.62
//!  1.00         2.07   2.13   2.05   1.74   1.33
//! ```
//!
//! Losslessness is a property of the matrix, and it does not carry the conclusion the
//! `Topology::Scatter` doc used to draw from it. The per-line gains are calibrated per
//! unit time from each loop's own length, diffusers included, so a single isolated line
//! decays at the requested time; what changes with mixing is which lines the energy
//! actually occupies. Why that lands 20 % long at the identity is not established here.
//!
//! Both figures survived the two checks that would have made them artefacts: the fall is
//! present in every octave band and not only broadband, so it is not the bend ADR-0023
//! warns about, and the fits are good throughout, r-squared 0.993 to 0.999, so it is not
//! a sparse tail defeating the fit at the unmixed end.
//!
//! Regenerate any of this with `--density-sweep` for the spine's own path, or by sweeping
//! `set_scatter` directly with the rest of the structure held still.
//!
//! # Why a matrix exponential
//!
//! Three simpler constructions were tried and rejected. Their figures cannot be
//! reproduced — the code is gone — so they are recorded here or lost:
//!
//! * **All pairs rotated by one shared angle.** Lexicographic order puts line 0 through
//!   `n-1` consecutive rotations before line 1 is touched, so early lines dominate. At 8
//!   lines the strongest path carried 57x the weakest.
//! * **All pairs rotated by fixed pseudo-random angles.** One sweep cannot reach a
//!   uniform orthogonal matrix however the angles are chosen, because the last rotations
//!   applied dominate. Measured 21x at 4 lines, one entry at 0.94 — nearly a permutation.
//! * **Gram-Schmidt of `(1-s)I + sT`** toward a uniform `T`. Singular near `s = 0.5`
//!   whenever `T` has an eigenvalue near -1, which a uniform `T` generally does.
//!
//! A fourth was measured rather than lost: **a sparse generator**, coupling each line to
//! only a few others. The ring case is the extreme, and it mixes better than this one by
//! fan-out while measuring worse in the tail — a circulant gives every line the same
//! spreading pattern one shift along, so the arrivals keep coinciding however wide each
//! row is. R33, and the log entry on why fan-out does not transfer between generator
//! families. Sparsity would save nothing either: `exp(sK)` is dense however sparse `K` is.
//!
//! Geodesic interpolation works: for skew-symmetric `K`, `exp(sK)` is orthogonal for
//! every `s`, is the identity at `s = 0`, keeps determinant +1, and passes no
//! singularity. A Gram-Schmidt pass afterwards makes orthogonality exact regardless of
//! series truncation.
//!
//! Determinant +1 throughout is why ping-pong is a separate topology rather than a point
//! on the scatter axis: the cyclic permutation is a single `n`-cycle with determinant
//! `(-1)^(n-1)`, and for even `n` that is in the other component of `O(n)`, which no
//! continuous energy-preserving path reaches.
//!
//! Narrower than it looks, though: a shift-by-`k` permutation has `gcd(k, n)` cycles and
//! determinant `(-1)^(n - gcd(k, n))`, so half are reachable — on 16 lines, shifts by 2,
//! 4, 6, 8, 10, 12 and 14. Negating one row of the single-cycle ring also gives +1. See
//! the `topology` bin for the computed table.

use std::f32::consts::FRAC_PI_4;

/// Maximum number of delay lines. Storage is always allocated for this many.
pub const MAX_LINES: usize = 16;

/// Mean rotation angle applied at `scatter = 1.0`, indexed by line count.
///
/// The angle that mixes best is not the same for every line count, so one constant
/// cannot serve. This was `FRAC_PI_2` for all of them, and the comment beside it claimed
/// a test had tuned it; no such test existed. A rotation of pi/2 in a plane is a signed
/// permutation — it moves energy from one line to another instead of spreading it — so
/// full scatter mixed *worse* than two thirds of it, badly at small counts. ADR-0026.
///
/// Measured, not derived: each entry is the angle maximising mean effective fan-out,
/// `1/sum(a^4)` per row, which is 1 for a permutation and `n` for all-to-all. Owned by
/// `mixing_rises_to_a_maximum_at_full_scatter`, which re-derives the property rather than
/// the figures. Index 0 is unused; one line cannot mix, so its angle is irrelevant.
///
/// These depend on [`GENERATOR_SEED`]: a different generator has a different optimum.
const BEST_ANGLE: [f32; MAX_LINES + 1] = [
    0.0, 0.0, FRAC_PI_4, 0.8553, 0.8938, 1.0218, 1.0344, 1.0344, 1.0595, 1.1027, 1.1223, 1.1530,
    1.1757, 1.1773, 1.1922, 1.2032, 1.2150,
];

/// Seed for the generator entries. Changing it changes the character of the scatter
/// matrix, so it is fixed deliberately rather than derived from anything.
///
/// Better-mixing seeds exist and are not worth having. Ranked over fifteen hundred of
/// them this one is unremarkable, and those near the top reach the same echo density once
/// the capture is averaged over mode layouts — the gain is in the objective rather than
/// in the tail. R33.
const GENERATOR_SEED: u32 = 0x5EED_1234;

/// Taylor order used for the matrix exponential; ample once the argument is scaled
/// below 0.5 in infinity norm.
const EXP_ORDER: u32 = 10;

type Matrix = [[f32; MAX_LINES]; MAX_LINES];

/// How the lines feed each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Topology {
    /// Continuous scatter: identity at 0, full all-to-all mixing at 1. Lossless at every
    /// setting, which is not the same as neutral — see the module docs, "What scatter
    /// does". Decay shortens as scatter rises.
    #[default]
    Scatter,
    /// Cyclic permutation: energy walks line 0 -> 1 -> ... -> n-1 -> 0. With per-line
    /// pan that is energy travelling across the stereo field. Orthogonal, but not
    /// reachable continuously from the identity, hence its own topology.
    PingPong,
    /// `groups` independent rings. Energy walks each ring and **never crosses between
    /// them**, so the network becomes that many separate reverbs sharing one input.
    ///
    /// `Rings { groups: 1 }` is exactly [`Topology::PingPong`]. The group count must
    /// divide the line count for the rings to be equal, so a request that does not is
    /// taken down to the nearest achievable one rather than refused.
    ///
    /// A shift-by-`k` permutation has `gcd(k, n)` disjoint cycles and determinant
    /// `(-1)^(n - gcd(k, n))`, so unlike the single ring, **half of these are reachable
    /// continuously from the identity**: on 16 lines, 2, 4 and 8 groups all have
    /// determinant +1. See `reverb-measure --bin topology`.
    Rings { groups: usize },
}

#[derive(Clone, Debug)]
pub struct Mixer {
    n: usize,
    scatter: f32,
    ring_amount: f32,
    topology: Topology,
    a: Matrix,
    /// Skew-symmetric generator with unit-ish entries, fixed for the life of the mixer.
    generator: Matrix,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new(4)
    }
}

/// Largest divisor of `n` that is at most `requested`.
///
/// Rings have to be equal in length, so the group count must divide the line count.
/// Rather than refuse an impossible combination, this takes the nearest achievable count
/// downward, so sweeping the control never lands on nothing: 3 groups over 16 lines
/// becomes 2, and 8 over 6 becomes 3.
/// A fractional power of the ring permutation, as an `m` x `m` matrix.
///
/// This is what makes a ring a *position* rather than a mode. The plain cycle over an
/// even line count has determinant -1, so it lies outside SO(m) and **no continuous path
/// to it from the identity exists** — the obstruction is topological, not a matter of
/// finding a cleverer interpolation. Negating one entry fixes it: the negacyclic shift,
/// which sends the last line back to the first with inverted polarity, has determinant
/// +1 for even `m`, and its eigenvalues are the `m`-th roots of -1. None of those is -1
/// itself when `m` is even, so every eigenvalue sits in a conjugate pair and a real
/// fractional power exists. For odd `m` the plain cycle already has determinant +1 and
/// its own eigenvalues avoid -1, so that one is used unchanged.
///
/// So full ring amount inverts polarity once per lap at even ring lengths. Unavoidable
/// while keeping continuity — the plain even cycle or a continuous control, not both —
/// and audible at two lines, where it breaks the period-two symmetry that makes short
/// rings ring.
///
/// Derivation. With eigenvalues `exp(i*theta_k)` and eigenvectors `lambda_k^-p`, the
/// projectors give `S^t[q][p] = (1/m) * sum_k cos(theta_k * (t + p - q))`, the imaginary
/// parts cancelling because the eigenvalues are conjugate-paired. At `t = 1` that is
/// exactly the permutation: the argument is 0 where `q = p + 1`, giving 1; it sums the
/// `m`-th roots of -1 to 0 elsewhere; and it reaches `theta_k * m = pi * (2k + 1)` in the
/// wrap-around corner, giving -1.
fn cycle_power(m: usize, t: f32) -> Vec<Vec<f32>> {
    // A ring of one line is a line feeding itself. Negating that would invert polarity
    // every pass, which is a different effect and not a ring.
    if m <= 1 {
        return vec![vec![1.0]];
    }
    let mut out = vec![vec![0.0f32; m]; m];
    for (q, row) in out.iter_mut().enumerate() {
        for (p, cell) in row.iter_mut().enumerate() {
            let mut acc = 0.0f64;
            for k in 0..m {
                let raw = if m % 2 == 0 {
                    // Roots of -1: the signed ring, needed for even lengths.
                    std::f64::consts::PI * (2 * k + 1) as f64 / m as f64
                } else {
                    // Roots of unity: the plain ring already works for odd lengths.
                    2.0 * std::f64::consts::PI * k as f64 / m as f64
                };
                // The principal argument, and not a detail to be skipped. An angle and
                // that angle plus 2*pi are the same eigenvalue, so they agree at t = 1
                // and disagree at every t in between; taking them raw puts the path
                // outside the orthogonal group. At two lines it produced an all-zero
                // matrix half way along, which the orthogonality test caught.
                let theta = if raw > std::f64::consts::PI {
                    raw - 2.0 * std::f64::consts::PI
                } else {
                    raw
                };
                acc += (theta * (t as f64 + p as f64 - q as f64)).cos();
            }
            *cell = (acc / m as f64) as f32;
        }
    }
    out
}

fn effective_groups(n: usize, requested: usize) -> usize {
    let requested = requested.clamp(1, n.max(1));
    (1..=requested).rev().find(|g| n % g == 0).unwrap_or(1)
}

fn identity(n: usize) -> Matrix {
    let mut m = [[0.0; MAX_LINES]; MAX_LINES];
    for (i, row) in m.iter_mut().enumerate().take(n) {
        row[i] = 1.0;
    }
    m
}

fn matmul(a: &Matrix, b: &Matrix, n: usize) -> Matrix {
    let mut c = [[0.0; MAX_LINES]; MAX_LINES];
    for i in 0..n {
        for k in 0..n {
            let aik = a[i][k];
            if aik == 0.0 {
                continue;
            }
            for j in 0..n {
                c[i][j] += aik * b[k][j];
            }
        }
    }
    c
}

/// `exp(m)` by scaling and squaring with a Taylor series.
fn matrix_exp(m: &Matrix, n: usize) -> Matrix {
    let mut norm = 0.0f32;
    for row in m.iter().take(n) {
        let sum: f32 = row.iter().take(n).map(|v| v.abs()).sum();
        norm = norm.max(sum);
    }
    let squarings = if norm > 0.5 {
        (norm / 0.5).log2().ceil() as u32
    } else {
        0
    };
    let scale = 1.0 / (1u32 << squarings) as f32;

    let mut x = [[0.0; MAX_LINES]; MAX_LINES];
    for i in 0..n {
        for j in 0..n {
            x[i][j] = m[i][j] * scale;
        }
    }

    let mut result = identity(n);
    let mut term = identity(n);
    for order in 1..=EXP_ORDER {
        // term <- term * x / order, so no factorial ever has to be represented.
        term = matmul(&term, &x, n);
        let inv = 1.0 / order as f32;
        for i in 0..n {
            for j in 0..n {
                term[i][j] *= inv;
                result[i][j] += term[i][j];
            }
        }
    }
    for _ in 0..squarings {
        result = matmul(&result, &result, n);
    }
    result
}

/// Modified Gram-Schmidt on the rows, making the matrix exactly orthonormal.
fn orthonormalize(a: &mut Matrix, n: usize) {
    for i in 0..n {
        for p in 0..i {
            let dot: f32 = (0..n).map(|k| a[i][k] * a[p][k]).sum();
            // Split so the row being corrected and the row it is projected against are
            // two separate borrows; `p < i` always, so the pivot is in the lower half.
            let (done, rest) = a.split_at_mut(i);
            for (v, basis) in rest[0].iter_mut().zip(done[p].iter()).take(n) {
                *v -= dot * basis;
            }
        }
        let norm: f32 = (0..n).map(|k| a[i][k] * a[i][k]).sum::<f32>().sqrt();
        if norm > 1e-20 {
            let inv = 1.0 / norm;
            for v in a[i].iter_mut().take(n) {
                *v *= inv;
            }
        }
    }
}

impl Mixer {
    pub fn new(lines: usize) -> Self {
        let mut generator = [[0.0f32; MAX_LINES]; MAX_LINES];
        let mut seed = GENERATOR_SEED;
        // Indexed rather than iterated: each draw writes a cell and its transpose, which
        // are in two different rows, so an iterator over rows cannot reach both.
        #[allow(clippy::needless_range_loop)]
        for i in 0..MAX_LINES {
            for j in (i + 1)..MAX_LINES {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                // Unit magnitude with a pseudo-random sign: the magnitude has to be
                // predictable, or a small line count ends up with its single pair
                // rotated by whatever one draw happened to give.
                let unit = if (seed >> 16) & 1 == 0 { 1.0 } else { -1.0 };
                generator[i][j] = unit;
                generator[j][i] = -unit;
            }
        }
        let mut mixer = Self {
            n: lines.clamp(1, MAX_LINES),
            scatter: 1.0,
            ring_amount: 1.0,
            topology: Topology::Scatter,
            a: [[0.0; MAX_LINES]; MAX_LINES],
            generator,
        };
        mixer.rebuild();
        mixer
    }

    pub fn lines(&self) -> usize {
        self.n
    }

    pub fn scatter(&self) -> f32 {
        self.scatter
    }

    pub fn topology(&self) -> Topology {
        self.topology
    }

    /// Set the active line count. Rebuilds the matrix, so call this at block rate at
    /// the fastest, never per sample.
    pub fn set_lines(&mut self, lines: usize) {
        let lines = lines.clamp(1, MAX_LINES);
        if lines != self.n {
            self.n = lines;
            self.rebuild();
        }
    }

    /// 0.0 leaves the lines independent (identity); 1.0 is full all-to-all mixing.
    pub fn set_scatter(&mut self, scatter: f32) {
        let scatter = scatter.clamp(0.0, 1.0);
        if scatter != self.scatter {
            self.scatter = scatter;
            self.rebuild();
        }
    }

    pub fn set_topology(&mut self, topology: Topology) {
        if topology != self.topology {
            self.topology = topology;
            self.rebuild();
        }
    }

    /// The matrix itself, for tests and diagnostics.
    pub fn matrix(&self) -> &Matrix {
        &self.a
    }

    /// How many independent rings the current topology actually gives.
    ///
    /// Scatter mixes everything, so it is one group by this measure.
    pub fn groups(&self) -> usize {
        match self.topology {
            Topology::Scatter => 1,
            Topology::PingPong => 1,
            Topology::Rings { groups } => effective_groups(self.n, groups),
        }
    }

    /// `groups` equal disjoint cycles over the active lines.
    ///
    /// Each ring is a cyclic permutation of its own lines and touches no others, so the
    /// matrix is a permutation matrix and therefore orthogonal: the decay calibration
    /// holds whatever the group count.
    /// `groups` equal disjoint cycles over the active lines, interleaved.
    ///
    /// This is exactly the shift-by-`groups` permutation, which has `gcd(groups, n)`
    /// cycles — and since the count is chosen to divide `n`, that is `groups` cycles of
    /// `n / groups` lines each. One line of code, and it gives the right membership for
    /// free: ring `j` holds lines `j`, `j + groups`, `j + 2*groups`, and so on.
    ///
    /// Interleaving matters rather than being merely tidy. Contiguous blocks would put
    /// every short delay in one ring and every long delay in another, which makes the
    /// rings *different* reverbs — measured, one side came out 1.7x the other's level.
    /// Striding gives each ring the same spread of delay lengths, so the rings are
    /// matched, which is what a dual-mono tail needs.
    /// How far round the ring the mixing has travelled: 0 is the identity, 1 the full
    /// ring permutation.
    ///
    /// Continuous and orthogonal at every setting, so decay never moves — the same
    /// guarantee Scatter gives, on a different axis. See `cycle_power` for why the
    /// full position inverts polarity once per lap when the ring length is even, and why
    /// that cannot be avoided.
    pub fn set_ring_amount(&mut self, amount: f32) {
        self.ring_amount = amount.clamp(0.0, 1.0);
        self.rebuild();
    }

    pub fn ring_amount(&self) -> f32 {
        self.ring_amount
    }

    fn build_rings(&mut self, groups: usize) {
        let n = self.n;
        let g = effective_groups(n, groups);
        let m = n / g;
        let t = self.ring_amount;
        self.a = [[0.0; MAX_LINES]; MAX_LINES];
        for i in n..MAX_LINES {
            self.a[i][i] = 1.0;
        }

        // Exact fast paths at the ends, so "off" and "full" are bit-exact rather than
        // merely very close, and the common case costs no trigonometry.
        if t == 0.0 {
            for i in 0..n {
                self.a[i][i] = 1.0;
            }
            return;
        }
        if t == 1.0 {
            // Shift by `g`: the strided permutation, whose cycles are the rings. The
            // wrap-around entry carries the sign that makes the even-length ring
            // continuously reachable, matching what cycle_power approaches.
            for i in 0..n {
                let to = (i + g) % n;
                // Wrapping means leaving the end of a ring and returning to its start.
                let wrapped = m % 2 == 0 && m > 1 && to < g;
                self.a[to][i] = if wrapped { -1.0 } else { 1.0 };
            }
            return;
        }

        // Ring j holds lines j, j + g, j + 2g, ..., so position p in that ring is line
        // j + p*g. The fractional power acts inside each ring and never across them.
        let power = cycle_power(m, t);
        for j in 0..g {
            for (q, row) in power.iter().enumerate() {
                for (p, &v) in row.iter().enumerate() {
                    self.a[j + q * g][j + p * g] = v;
                }
            }
        }
    }

    fn rebuild(&mut self) {
        let n = self.n;
        match self.topology {
            Topology::PingPong => self.build_rings(1),
            Topology::Rings { groups } => self.build_rings(groups),
            Topology::Scatter => {
                if self.scatter == 0.0 || n == 1 {
                    self.a = identity(MAX_LINES);
                    return;
                }
                // A skew matrix with unit entries has mean eigenvalue magnitude
                // sqrt(n-1), so dividing by it makes `scatter` mean the same rotation
                // angle whatever the line count. Normalising by sqrt(n) instead
                // over-rotates, and the mixing then stops rising with the control.
                let spread = ((n - 1) as f32).sqrt().max(1.0);
                let amount = self.scatter * BEST_ANGLE[n] / spread;
                let mut k = [[0.0; MAX_LINES]; MAX_LINES];
                for (krow, grow) in k.iter_mut().zip(self.generator.iter()).take(n) {
                    for (kv, gv) in krow.iter_mut().zip(grow.iter()).take(n) {
                        *kv = gv * amount;
                    }
                }
                self.a = matrix_exp(&k, n);
                orthonormalize(&mut self.a, n);
                for (i, row) in self.a.iter_mut().enumerate().skip(n) {
                    row[i] = 1.0;
                }
            }
        }
    }

    /// `y = A x` over the active lines. `y[n..]` is left untouched.
    ///
    /// Dispatched rather than one loop over `self.n`: a runtime inner bound stops LLVM
    /// vectorising the inner product, and that bound was the cost, not the arithmetic.
    /// Do not fold it back. `glam` cannot replace this either — it stops at `Mat4`.
    /// `matvec` measures both.
    ///
    /// Five arms cover every count because R11 made line counts powers of two; the
    /// fallback is unreachable, and slow rather than wrong.
    #[inline]
    pub fn apply(&self, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
        match self.n {
            16 => Self::apply_n::<16>(&self.a, x, y),
            8 => Self::apply_n::<8>(&self.a, x, y),
            4 => Self::apply_n::<4>(&self.a, x, y),
            2 => Self::apply_n::<2>(&self.a, x, y),
            1 => Self::apply_n::<1>(&self.a, x, y),
            n => {
                for (yi, row) in y.iter_mut().zip(self.a.iter()).take(n) {
                    let mut acc = 0.0;
                    for (&aij, &xj) in row.iter().zip(x.iter()).take(n) {
                        acc += aij * xj;
                    }
                    *yi = acc;
                }
            }
        }
    }

    /// `y = A x` with both bounds known at compile time.
    #[inline(always)]
    fn apply_n<const N: usize>(a: &Matrix, x: &[f32; MAX_LINES], y: &mut [f32; MAX_LINES]) {
        for i in 0..N {
            let row = &a[i];
            let mut acc = 0.0;
            for j in 0..N {
                acc += row[j] * x[j];
            }
            y[i] = acc;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE_COUNTS: [usize; 9] = [1, 2, 4, 6, 8, 10, 12, 14, 16];

    /// Largest deviation of `A A^T` from the identity over the active lines.
    fn orthogonality_error(m: &Mixer) -> f32 {
        let n = m.lines();
        let a = m.matrix();
        let mut worst = 0.0f32;
        for i in 0..n {
            for j in 0..n {
                let dot: f32 = (0..n).map(|k| a[i][k] * a[j][k]).sum();
                let want = if i == j { 1.0 } else { 0.0 };
                worst = worst.max((dot - want).abs());
            }
        }
        worst
    }

    #[test]
    fn every_line_count_and_scatter_is_orthogonal() {
        for n in LINE_COUNTS {
            for step in 0..=10 {
                let mut m = Mixer::new(n);
                m.set_scatter(step as f32 / 10.0);
                let err = orthogonality_error(&m);
                assert!(err < 1e-5, "n={n} scatter={step} error {err}");
            }
        }
    }

    #[test]
    fn ping_pong_is_orthogonal_for_every_line_count() {
        for n in LINE_COUNTS {
            let mut m = Mixer::new(n);
            m.set_topology(Topology::PingPong);
            assert!(orthogonality_error(&m) < 1e-6, "n={n}");
        }
    }

    #[test]
    fn zero_scatter_is_the_identity() {
        let mut m = Mixer::new(16);
        m.set_scatter(0.0);
        let a = m.matrix();
        for (i, row) in a.iter().enumerate() {
            for (j, &v) in row.iter().enumerate() {
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((v - want).abs() < 1e-7, "a[{i}][{j}] = {v}");
            }
        }
    }

    /// A Haar-uniform orthogonal matrix has entries spread around `1/sqrt(n)`, so some
    /// single-pass paths are near zero by chance and that is not a defect — demanding
    /// equal magnitudes would be demanding a Hadamard, not a good mix. What matters is
    /// that no line is isolated: most of each line's input should arrive from elsewhere.
    #[test]
    fn no_line_is_isolated_at_full_scatter() {
        for n in [2, 4, 8, 16] {
            let mut m = Mixer::new(n);
            m.set_scatter(1.0);
            let a = m.matrix();
            let mut worst_diagonal = 0.0f32;
            let mut least_foreign = 1.0f32;
            for (i, row) in a.iter().enumerate().take(n) {
                worst_diagonal = worst_diagonal.max(row[i].abs());
                // Rows are unit length, so this is the share of line i's input that
                // arrives from somewhere other than itself.
                least_foreign = least_foreign.min(1.0 - row[i] * row[i]);
            }
            println!("n={n:2} max|diag|={worst_diagonal:.3} min foreign={least_foreign:.3}");
            assert!(
                worst_diagonal < 0.8,
                "n={n}: line feeds mostly itself ({worst_diagonal})"
            );
            assert!(
                least_foreign > 0.4,
                "n={n}: line nearly isolated ({least_foreign})"
            );
        }
    }

    /// Energy injected into one line must reach every line quickly, which is what makes
    /// the tail develop evenly.
    ///
    /// The metric integrates over several passes rather than sampling one, because for
    /// two lines maximal mixing *is* a quarter-turn rotation: it alternates between the
    /// lines instead of spreading within a single pass, and that is correct.
    #[test]
    fn energy_reaches_every_line_quickly() {
        for n in [2, 4, 8, 16] {
            let mut m = Mixer::new(n);
            m.set_scatter(1.0);
            let mut x = [0.0f32; MAX_LINES];
            x[0] = 1.0;
            let mut y = [0.0f32; MAX_LINES];
            let mut received = [0.0f32; MAX_LINES];
            const PASSES: usize = 4;
            for _ in 0..PASSES {
                m.apply(&x, &mut y);
                for i in 0..n {
                    received[i] += y[i] * y[i];
                }
                x = y;
            }
            let uniform_share = 1.0 / n as f32;
            let least = (0..n).map(|i| received[i]).fold(f32::INFINITY, f32::min) / PASSES as f32;
            println!("n={n:2} over {PASSES} passes: least={least:.4} uniform={uniform_share:.4}");
            assert!(
                least > uniform_share * 0.05,
                "n={n}: line stranded, {least} against uniform {uniform_share}"
            );
        }
    }

    /// Mixing must increase with the control. Strict monotonicity at every step is not
    /// claimed: the generator's eigen-angles are spread around the mean, so individual
    /// planes can pass a quarter turn and come back slightly. The ordering across the
    /// range is what a user turning the knob actually experiences.
    #[test]
    fn scatter_opens_the_mix() {
        let off_diagonal_energy = |scatter: f32| -> f32 {
            let mut m = Mixer::new(8);
            m.set_scatter(scatter);
            let a = m.matrix();
            (0..8)
                .flat_map(|i| (0..8).map(move |j| (i, j)))
                .filter(|(i, j)| i != j)
                .map(|(i, j)| a[i][j] * a[i][j])
                .sum()
        };
        let (none, half, full) = (
            off_diagonal_energy(0.0),
            off_diagonal_energy(0.5),
            off_diagonal_energy(1.0),
        );
        println!("off-diagonal energy: 0.0 -> {none:.3}, 0.5 -> {half:.3}, 1.0 -> {full:.3}");
        assert!(none < 1e-6, "scatter 0 should be the identity");
        assert!(half > none, "half scatter did not open the mix");
        assert!(full > half, "full scatter mixed less than half");
    }

    #[test]
    fn ping_pong_walks_energy_around_the_ring() {
        let mut m = Mixer::new(4);
        m.set_topology(Topology::PingPong);
        let mut x = [0.0f32; MAX_LINES];
        x[0] = 1.0;
        let mut y = [0.0f32; MAX_LINES];
        // Four lines is an even ring, so closing the lap inverts polarity. That sign is
        // not incidental: it is what puts the ring in SO(4) and so makes the continuous
        // ring amount possible at all. See `cycle_power`.
        for (expected, sign) in [(1usize, 1.0f32), (2, 1.0), (3, 1.0), (0, -1.0)] {
            m.apply(&x, &mut y);
            assert!(
                (y[expected] - sign).abs() < 1e-6,
                "expected {sign} at line {expected}, found {}",
                y[expected]
            );
            x = y;
        }
    }

    #[test]
    fn apply_preserves_energy() {
        for n in LINE_COUNTS {
            let mut m = Mixer::new(n);
            m.set_scatter(0.7);
            let mut x = [0.0f32; MAX_LINES];
            for (i, v) in x.iter_mut().enumerate().take(n) {
                *v = ((i as f32 + 1.0) * 0.7).sin();
            }
            let before: f32 = x.iter().take(n).map(|v| v * v).sum();
            let mut y = [0.0f32; MAX_LINES];
            m.apply(&x, &mut y);
            let after: f32 = y.iter().take(n).map(|v| v * v).sum();
            assert!(
                (after / before - 1.0).abs() < 1e-5,
                "n={n}: {before} -> {after}"
            );
        }
    }

    #[test]
    fn energy_never_leaves_its_ring() {
        // The whole point of the topology. Energy put into one ring must stay there for
        // any number of passes, which is what makes the groups independent reverbs
        // rather than a differently-shaped single one.
        for (n, groups) in [(16, 2), (16, 4), (16, 8), (8, 2), (8, 4), (4, 2), (12, 3)] {
            let mut m = Mixer::new(n);
            m.set_topology(Topology::Rings { groups });
            let g = m.groups();
            assert_eq!(g, groups, "{n} lines wanted {groups} groups, got {g}");
            // Inject into line 0, which belongs to ring 0: lines 0, g, 2g, ...
            let mut state = [0.0f32; MAX_LINES];
            state[0] = 1.0;
            for pass in 0..(n * 3) {
                let mut next = [0.0f32; MAX_LINES];
                m.apply(&state, &mut next);
                state = next;
                for (line, &energy) in state.iter().enumerate().take(n) {
                    // Ring 0 is lines 0, g, 2g, ...; every other line belongs
                    // to a different ring and must stay silent.
                    if line % g == 0 {
                        continue;
                    }
                    assert!(
                        energy.abs() < 1e-6,
                        "{n} lines / {groups} groups: pass {pass} leaked {energy} into line \
                         {line}, which belongs to another ring"
                    );
                }
            }
        }
    }

    #[test]
    fn every_ring_count_is_orthogonal() {
        // Permutation matrices are orthogonal, so the decay calibration holds at every
        // group count. If this failed, changing the group count would change the decay.
        for n in [1usize, 2, 4, 6, 8, 12, 16] {
            for groups in 1..=n {
                let mut m = Mixer::new(n);
                m.set_topology(Topology::Rings { groups });
                let err = orthogonality_error(&m);
                assert!(
                    err < 1e-5,
                    "{n} lines / {groups} groups: orthogonality error {err}"
                );
            }
        }
    }

    #[test]
    fn a_single_ring_is_exactly_ping_pong() {
        // Rings { groups: 1 } is the old topology, and must be bit-identical to it or
        // existing presets and sessions would change sound.
        for n in [1usize, 2, 4, 8, 16] {
            let mut one = Mixer::new(n);
            one.set_topology(Topology::Rings { groups: 1 });
            let mut pp = Mixer::new(n);
            pp.set_topology(Topology::PingPong);
            let (mut a, mut b) = ([0.0f32; MAX_LINES], [0.0f32; MAX_LINES]);
            let mut input = [0.0f32; MAX_LINES];
            for (i, v) in input.iter_mut().enumerate().take(n) {
                *v = (i as f32 + 1.0) * 0.37;
            }
            one.apply(&input, &mut a);
            pp.apply(&input, &mut b);
            for i in 0..n {
                assert_eq!(a[i], b[i], "{n} lines, line {i}");
            }
        }
    }

    #[test]
    fn an_impossible_group_count_falls_back_to_a_divisor() {
        // Rings must be equal, so the count has to divide the line count. Refusing would
        // make the control lumpy to sweep; taking the nearest divisor downward does not.
        for (n, asked, want) in [
            (16, 3, 2),
            (16, 5, 4),
            (16, 7, 4),
            (16, 9, 8),
            (16, 100, 16),
            (6, 4, 3),
            (6, 5, 3),
            (12, 7, 6),
            (1, 4, 1),
        ] {
            let mut m = Mixer::new(n);
            m.set_topology(Topology::Rings { groups: asked });
            assert_eq!(m.groups(), want, "{n} lines, asked {asked}");
        }
    }

    #[test]
    fn every_ring_amount_is_orthogonal() {
        // The decay guarantee. If this failed, sweeping the ring control would change
        // the decay time, which is the one thing the mixer must never do.
        for n in [2usize, 4, 6, 8, 12, 16] {
            for groups in [1usize, 2, 4] {
                if n % groups != 0 {
                    continue;
                }
                for step in 0..=20 {
                    let t = step as f32 / 20.0;
                    let mut m = Mixer::new(n);
                    m.set_topology(Topology::Rings { groups });
                    m.set_ring_amount(t);
                    let err = orthogonality_error(&m);
                    assert!(
                        err < 1e-4,
                        "{n} lines / {groups} groups at amount {t}: orthogonality {err}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_ring_path_runs_from_identity_to_the_permutation() {
        let mut m = Mixer::new(8);
        m.set_topology(Topology::Rings { groups: 1 });

        m.set_ring_amount(0.0);
        for i in 0..8 {
            for j in 0..8 {
                let want = if i == j { 1.0 } else { 0.0 };
                assert_eq!(m.matrix()[i][j], want, "amount 0 is not the identity");
            }
        }

        m.set_ring_amount(1.0);
        for i in 0..8 {
            let to = (i + 1) % 8;
            // Eight is even, so the wrap entry is negative: that sign is what puts the
            // matrix in SO(8) and makes the whole path possible.
            let want = if to == 0 { -1.0 } else { 1.0 };
            assert_eq!(m.matrix()[to][i], want, "amount 1, line {i}");
        }
    }

    #[test]
    fn the_ring_path_is_continuous() {
        // A position rather than a mode means no jumps anywhere along the sweep,
        // including at the two ends where the exact fast paths take over.
        for n in [2usize, 4, 8, 16] {
            let mut prev: Option<Vec<f32>> = None;
            for step in 0..=200 {
                let t = step as f32 / 200.0;
                let mut m = Mixer::new(n);
                m.set_topology(Topology::Rings { groups: 1 });
                m.set_ring_amount(t);
                let flat: Vec<f32> = (0..n)
                    .flat_map(|i| (0..n).map(move |j| (i, j)))
                    .map(|(i, j)| m.matrix()[i][j])
                    .collect();
                if let Some(before) = &prev {
                    let jump = flat
                        .iter()
                        .zip(before)
                        .map(|(a, b)| (a - b).abs())
                        .fold(0.0f32, f32::max);
                    assert!(
                        jump < 0.1,
                        "{n} lines: the matrix jumped {jump} between amount {} and {t}",
                        t - 0.005
                    );
                }
                prev = Some(flat);
            }
        }
    }

    #[test]
    fn fractional_ring_amounts_still_respect_the_groups() {
        // Continuity must not quietly reconnect rings that are meant to be separate,
        // or dual mono would leak as soon as the control left its end stop.
        for (n, groups) in [(16usize, 2usize), (16, 4), (8, 2), (12, 3)] {
            for step in 1..20 {
                let t = step as f32 / 20.0;
                let mut m = Mixer::new(n);
                m.set_topology(Topology::Rings { groups });
                m.set_ring_amount(t);
                for i in 0..n {
                    for j in 0..n {
                        if i % groups != j % groups {
                            assert!(
                                m.matrix()[i][j].abs() < 1e-5,
                                "{n}/{groups} at {t}: line {j} reaches line {i} across rings"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_ring_is_always_a_rotation_never_a_reflection() {
        // The claim the continuous ring rests on, and the backlog stated it for "every
        // n" having only ever tested even ones. The truth is a pair of cases: an n-cycle
        // has determinant (-1)^(n-1), so it is already +1 for odd n and -1 for even n,
        // and negating the wrap entry multiplies by -1. So the plain cycle serves odd
        // lengths and the signed cycle even ones, and exactly one of the two is a
        // rotation at any n. A reflection has no continuous path from the identity.
        fn determinant(m: &Mixer, n: usize) -> f32 {
            let mut a: Vec<Vec<f32>> = (0..n)
                .map(|i| (0..n).map(|j| m.matrix()[i][j]).collect())
                .collect();
            let mut det = 1.0f32;
            for col in 0..n {
                let (mut pivot, mut best) = (col, a[col][col].abs());
                for (row, r) in a.iter().enumerate().take(n).skip(col + 1) {
                    if r[col].abs() > best {
                        best = r[col].abs();
                        pivot = row;
                    }
                }
                if best < 1e-9 {
                    return 0.0;
                }
                if pivot != col {
                    a.swap(pivot, col);
                    det = -det;
                }
                det *= a[col][col];
                for row in (col + 1)..n {
                    let f = a[row][col] / a[col][col];
                    // Split for the same reason `orthonormalize` does: the row being
                    // eliminated and the pivot row are two borrows of one matrix, and
                    // `col < row` always.
                    let (upper, lower) = a.split_at_mut(row);
                    for (v, p) in lower[0].iter_mut().zip(upper[col].iter()).take(n).skip(col) {
                        *v -= f * p;
                    }
                }
            }
            det
        }

        // Odd lengths included this time, which is where the loose claim would have shown.
        for n in [2usize, 3, 4, 5, 6, 7, 8, 9, 12, 15, 16] {
            let mut m = Mixer::new(n);
            m.set_topology(Topology::Rings { groups: 1 });
            let det = determinant(&m, n);
            assert!(
                (det - 1.0).abs() < 1e-3,
                "{n} lines: ring determinant {det}, so it is a reflection and no \
                 continuous path to it exists"
            );
        }
    }
    /// Mean effective fan-out of the matrix: how many lines a line feeds.
    ///
    /// `1/sum(a^4)` on a unit-norm row, averaged. 1 means the row feeds a single line, so
    /// the identity and any permutation both read 1; `n` means it feeds all of them
    /// equally. The objective `BEST_ANGLE` was measured against.
    fn fan_out(m: &Mixer, n: usize) -> f32 {
        let a = m.matrix();
        let mut total = 0.0;
        for row in a.iter().take(n) {
            let (mut s2, mut s4) = (0.0f32, 0.0f32);
            for &aij in row.iter().take(n) {
                let v = aij * aij;
                s2 += v;
                s4 += v * v;
            }
            total += if s4 > 0.0 { s2 * s2 / s4 } else { 0.0 };
        }
        total / n as f32
    }

    /// Scatter mixes more the further you turn it, and most at the top.
    ///
    /// What `Topology::Scatter` claims — identity at 0, full mixing at 1 — and what was
    /// false before ADR-0026: at pi/2 the rotation is a signed permutation, so the matrix
    /// came back towards unmixed as the control approached 1. At four lines the peak sat
    /// at 0.57 and full scatter gave 1.21 against 2.73 there.
    ///
    /// This owns `BEST_ANGLE` by testing the property, not the figures: no entry can be
    /// raised without breaking the maximum, or lowered without breaking it too.
    #[test]
    fn mixing_rises_to_a_maximum_at_full_scatter() {
        // From two: one line has nothing to mix with, so it reads 1.0 at every scatter
        // and has no maximum to find.
        for n in 2..=MAX_LINES {
            let mut previous = 0.0;
            let mut best = (0.0f32, 0.0f32);
            for step in 0..=100 {
                let scatter = step as f32 / 100.0;
                let mut m = Mixer::new(n);
                m.set_scatter(scatter);
                let f = fan_out(&m, n);
                // Tolerance because the generator is random: the climb is not perfectly
                // smooth, and a strict comparison would fail on sampling noise rather
                // than on a real reversal.
                assert!(
                    f >= previous - 2e-3,
                    "{n} lines: mixing falls from {previous:.3} to {f:.3} \
                     as scatter reaches {scatter:.2}"
                );
                previous = f;
                if f > best.1 {
                    best = (scatter, f);
                }
            }
            // Nothing beats full, rather than the maximum landing exactly at 1.00: near
            // the top the curve is flat enough that which sample wins is noise, and the
            // claim being made is that turning it up never costs you mixing.
            let mut full = Mixer::new(n);
            full.set_scatter(1.0);
            let at_full = fan_out(&full, n);
            assert!(
                at_full >= best.1 - 2e-3,
                "{n} lines: scatter {:.2} mixes better than full, {:.3} against {at_full:.3}",
                best.0,
                best.1
            );
        }
    }

    /// Two lines mix as well as two lines can, which fixes the table's first entry.
    ///
    /// One plane, so the matrix is a plain rotation and the best it can do is 45 degrees:
    /// both entries 1/sqrt(2), fan-out exactly 2. An analytic answer to check the measured
    /// objective against, and `BEST_ANGLE[2]` is pi/4 because of it. At pi/2 this read
    /// 1.000 — the rotation had become a swap.
    #[test]
    fn two_lines_mix_as_well_as_two_lines_can() {
        let mut m = Mixer::new(2);
        m.set_scatter(1.0);
        assert!(
            (fan_out(&m, 2) - 2.0).abs() < 1e-3,
            "two lines at full scatter fan out {:.4}, not 2",
            fan_out(&m, 2)
        );
        let a = m.matrix();
        for (i, row) in a.iter().enumerate().take(2) {
            for (j, &v) in row.iter().enumerate().take(2) {
                assert!(
                    (v.abs() - core::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3,
                    "entry [{i}][{j}] is {v:.4}, not 1/sqrt(2)"
                );
            }
        }
    }
}
