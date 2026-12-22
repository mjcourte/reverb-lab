//! Where each line sits in the stereo image.
//!
//! A ring is a circuit, so its pans sum to zero at every ring count; the star step is what
//! keeps a ring's neighbours from landing on top of each other. `../README.md` carries the
//! angle table.

/// How many lines ring `group` holds, when `n` lines are dealt round `groups` rings.
///
/// Strided dealing means ring g takes lines g, g+groups, g+2*groups, and so on, so the
/// rings differ in size whenever groups does not divide n. Extracted so the pan maths
/// and the test over it cannot drift apart: a test repeating the formula instead of
/// calling it passed the bug straight through.
pub(super) fn ring_members(n: usize, group: usize, groups: usize) -> usize {
    if groups == 0 || group >= n {
        return 1;
    }
    (n - group).div_ceil(groups).max(1)
}

/// Pan of the `k`th member of a ring of `m`: every position on the circle, walked as a
/// star polygon so consecutive stops land on opposite sides.
///
/// Stepping by `h` near `m/2` and coprime to `m` visits every position exactly once. On
/// eight members that is `+1, -0.71, 0, +0.71, -1, +0.71, 0, -0.71`, whose running sum
/// never exceeds 1 against 2.4 for a plain sweep. The running sum is the figure that
/// matters, not the mean, which is zero for any sensible pattern. `../README.md`.
pub(super) fn ring_pan(k: usize, m: usize, ring: usize, groups: usize) -> f32 {
    if m <= 1 {
        return 0.0;
    }
    let h = star_step(m);
    let pos = (k * h) % m;
    // Each ring is rotated by its own index, so the rings do not all begin at the same
    // place. Without this every ring's first member lands on the same pan, and with
    // input focus those are exactly the lines the input enters.
    let turn = pos as f32 / m as f32 + ring as f32 / groups.max(1) as f32;
    let angle = std::f32::consts::TAU * turn;
    // Quarter-turn offset above two members, so position 0 of ring 0 starts centred
    // rather than hard over. At two members there is no circuit to trace and the pair
    // belongs at the extremes, so it keeps the cosine.
    if m == 2 {
        angle.cos()
    } else {
        angle.sin()
    }
}

/// The largest step at most `m / 2` that is coprime to `m`, so stepping by it visits
/// every position of the circle before repeating. Always 1 for `m <= 3`, which is
/// correct: those have no room for a star.
pub(super) fn star_step(m: usize) -> usize {
    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    (1..=(m / 2).max(1))
        .rev()
        .find(|h| gcd(*h, m) == 1)
        .unwrap_or(1)
}

/// Pan position for line `i` of `n`, in [-1, 1], before `pan_spread` scales it.
///
/// Each magnitude is used once a side, so the positions sum to zero. Lines are ordered by
/// delay length, so a sum of zero is not enough: which side holds the shorter line of a
/// pair alternates, and the first pair to arrive takes the innermost position. Otherwise
/// one side always leads, and the ear places the whole tail there. `../README.md`.
pub(super) fn pan_pattern(i: usize, n: usize) -> f32 {
    if n <= 1 {
        return 0.0;
    }
    // An odd count leaves one line over. Centre it, so the sum is still zero.
    if n % 2 == 1 && i == n - 1 {
        return 0.0;
    }
    let pairs = n / 2;
    let pair = i / 2;
    // Counted from the outside in.
    let place = if pair == 0 { pairs - 1 } else { pair - 1 };
    let mag = if pairs <= 1 {
        1.0
    } else {
        1.0 - 0.7 * place as f32 / (pairs - 1) as f32
    };
    if i.is_multiple_of(2) == pair.is_multiple_of(2) {
        mag
    } else {
        -mag
    }
}
