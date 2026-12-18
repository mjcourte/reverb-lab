//! Two stereo delays in parallel from one feed, trading a share of their feedback.
//!
//! Each tap's [`Tap::cross`](crate::primitives::multitap::Tap::cross) is weighed in the same
//! sum as its send, so what crosses is taken out of what circulates rather than added on
//! top, and it joins the other delay's feedback write rather than its input. The pair is
//! then one two-line matrix whose column sums are still Feedback, which is why no setting of
//! the sends can run away on its own (`../../primitives/multitap/README.md`).
//!
//! The exchange is a block old. A sample-accurate one would need the two delays to be one
//! object, and that object is the network, which is the generalisation and not this.

use super::StereoDelay;

/// Two delays, A and B, and the buses each one routes to the other.
pub struct DelayPair {
    delays: [StereoDelay; 2],
    /// What each delay routed to the other last block, which is what the other reads this
    /// block, and where this block's goes. Double-buffered, because each reads what the
    /// *other* wrote, so the first delay's write must not land on the buffer the second
    /// has yet to read.
    sent: [[Vec<f32>; 2]; 2],
    next: [[Vec<f32>; 2]; 2],
}

impl DelayPair {
    /// Allocate both delays and their buses, off the audio thread.
    pub fn new(sample_rate: f32, max_delay_secs: f32, max_block: usize) -> Self {
        let bus = || [vec![0.0; max_block], vec![0.0; max_block]];
        Self {
            delays: [
                StereoDelay::new(sample_rate, max_delay_secs),
                StereoDelay::new(sample_rate, max_delay_secs),
            ],
            sent: [bus(), bus()],
            next: [bus(), bus()],
        }
    }

    /// Re-allocate for a new sample rate or block size, off the audio thread.
    pub fn prepare(&mut self, sample_rate: f32, max_delay_secs: f32, max_block: usize) {
        for d in &mut self.delays {
            d.set_sample_rate(sample_rate, max_delay_secs);
        }
        for bus in self.sent.iter_mut().chain(self.next.iter_mut()) {
            for side in bus {
                side.clear();
                side.resize(max_block, 0.0);
            }
        }
    }

    /// Both delays, A first, to be set up through their own setters.
    pub fn delays(&self) -> &[StereoDelay; 2] {
        &self.delays
    }

    pub fn delays_mut(&mut self) -> &mut [StereoDelay; 2] {
        &mut self.delays
    }

    /// Clear both lines and both buses, so the next block starts from silence.
    pub fn clear(&mut self) {
        for d in &mut self.delays {
            d.clear();
        }
        for bus in self.sent.iter_mut().chain(self.next.iter_mut()) {
            for side in bus {
                side.fill(0.0);
            }
        }
    }

    /// Run a block: both delays read `in_l`/`in_r` and write their wets apart, so the
    /// caller decides how much of each it hears.
    ///
    /// Every slice must be the same length, and no longer than the block this was
    /// allocated for.
    pub fn process(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        a: (&mut [f32], &mut [f32]),
        b: (&mut [f32], &mut [f32]),
    ) {
        let n = in_l.len();
        let [delay_a, delay_b] = &mut self.delays;
        let [sent_a, sent_b] = &self.sent;
        let [next_a, next_b] = &mut self.next;
        let (na_l, na_r) = next_a.split_at_mut(1);
        let (nb_l, nb_r) = next_b.split_at_mut(1);
        delay_a.process_crossed(
            in_l,
            in_r,
            Some((&sent_b[0][..n], &sent_b[1][..n])),
            a.0,
            a.1,
            Some((&mut na_l[0][..n], &mut na_r[0][..n])),
        );
        delay_b.process_crossed(
            in_l,
            in_r,
            Some((&sent_a[0][..n], &sent_a[1][..n])),
            b.0,
            b.1,
            Some((&mut nb_l[0][..n], &mut nb_r[0][..n])),
        );
        std::mem::swap(&mut self.sent, &mut self.next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::multitap::Tap;

    const SR: f32 = 48_000.0;
    const N: usize = 256;

    fn impulse_through(pair: &mut DelayPair, blocks: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut out_a, mut out_b) = (Vec::new(), Vec::new());
        for k in 0..blocks {
            let mut input = vec![0.0; N];
            if k == 0 {
                input[0] = 1.0;
            }
            let (mut al, mut ar, mut bl, mut br) =
                (vec![0.0; N], vec![0.0; N], vec![0.0; N], vec![0.0; N]);
            pair.process(&input, &input, (&mut al, &mut ar), (&mut bl, &mut br));
            out_a.extend(al.iter().zip(&ar).map(|(l, r)| l + r));
            out_b.extend(bl.iter().zip(&br).map(|(l, r)| l + r));
        }
        (out_a, out_b)
    }

    fn set(d: &mut StereoDelay, ms: f32, feedback: f32) {
        d.set_times_ms(ms, ms);
        d.snap_times();
        d.set_feedback(feedback);
    }

    /// With nothing crossing, each half of the pair is exactly a delay on its own.
    #[test]
    fn with_no_cross_send_each_delay_is_the_delay_alone() {
        let mut pair = DelayPair::new(SR, 1.0, N);
        let mut alone = StereoDelay::new(SR, 1.0);
        set(&mut pair.delays_mut()[0], 20.0, 0.6);
        set(&mut pair.delays_mut()[1], 35.0, 0.7);
        set(&mut alone, 20.0, 0.6);

        let (a, _) = impulse_through(&mut pair, 20);
        let mut reference = Vec::new();
        for k in 0..20 {
            let mut input = vec![0.0; N];
            if k == 0 {
                input[0] = 1.0;
            }
            let (mut l, mut r) = (vec![0.0; N], vec![0.0; N]);
            alone.process(&input, &input, &mut l, &mut r);
            reference.extend(l.iter().zip(&r).map(|(l, r)| l + r));
        }
        assert_eq!(
            a, reference,
            "delay A changed with B beside it and nothing crossing"
        );
    }

    /// A share sent across arrives in the other delay, which is the pair's whole point.
    #[test]
    fn a_cross_send_reaches_the_other_delay() {
        let quiet = |cross: f32| {
            let mut pair = DelayPair::new(SR, 1.0, N);
            let [a, b] = pair.delays_mut();
            set(a, 20.0, 0.8);
            set(b, 35.0, 0.0);
            // The base read never crosses, so the share rides on a second tap.
            a.set_taps(&[
                Tap::default(),
                Tap {
                    spacing: 0.5,
                    gain: 0.0,
                    cross,
                    ..Tap::default()
                },
            ]);
            // B's own loop is open, so whatever it plays past its one repeat came
            // across from A.
            let (_, out_b) = impulse_through(&mut pair, 40);
            // Past B's own single repeat, at 35 ms.
            let after = (0.040 * SR) as usize;
            out_b[after..].iter().map(|x| x * x).sum::<f32>()
        };
        assert_eq!(
            quiet(0.0),
            0.0,
            "B rang on with its loop open and nothing crossing"
        );
        assert!(quiet(0.5) > 1e-6, "nothing A sent across reached B");
    }
}
