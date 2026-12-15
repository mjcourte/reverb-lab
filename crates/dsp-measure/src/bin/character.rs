//! The three character flavours, each measured on the signature that distinguishes it.
//!
//! The point of the flavour being a choice rather than a position on one axis is that
//! each medium has blocks the others do not. So each gets its own measurement, and none
//! of the three would show up in the others' table.

use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::effects::stereo_delay::{Placement, StereoDelay};
use dsp_core::Character;
use dsp_measure::SAMPLE_RATE as SR;

fn run(mut d: StereoDelay, input: &[f32]) -> Vec<f32> {
    let block = 256usize;
    let mut out = Vec::with_capacity(input.len());
    let mut ol = vec![0.0f32; block];
    let mut or_ = vec![0.0f32; block];
    for chunk in input.chunks(block) {
        let n = chunk.len();
        d.process(chunk, chunk, &mut ol[..n], &mut or_[..n]);
        out.extend_from_slice(&ol[..n]);
    }
    out
}

fn delay_with(flavour: Flavour, amount: f32, ms: f32, fb: f32, damping: f32) -> StereoDelay {
    let mut d = StereoDelay::new(SR, 2.0);
    d.set_times_ms(ms, ms);
    d.snap_times();
    d.set_feedback(fb);
    d.set_crossfeed(0.0);
    d.set_placement(Placement::InLoop);
    CharacterSpine::new(flavour, amount).apply_to(&mut d, damping);
    d
}

/// Energy-weighted mean frequency: a cheap brightness reading, enough to show a filter
/// moving by an octave.
fn centroid(x: &[f32]) -> f32 {
    // One-pole split: the high part over the total, mapped back to a rough frequency.
    let mut lp = 0.0f32;
    // Split at 5 kHz, not 1: the BBD filter moves between about 3 and 20 kHz, and a
    // 1 kHz split put almost all the energy on one side and read 0.918 for everything.
    let a = (-std::f32::consts::TAU * 5_000.0 / SR).exp();
    let mut low = 0.0f32;
    let mut high = 0.0f32;
    for &v in x {
        lp = v * (1.0 - a) + lp * a;
        low += lp * lp;
        high += (v - lp) * (v - lp);
    }
    // A share, reported as such: 0 is all below the split, 1 is all above.
    high / (low + high).max(1e-20)
}

#[allow(dead_code)]
/// Share of a repeat's energy that is not the fundamental, by one-bin DFT subtraction.
fn impurity(x: &[f32], carrier_hz: f32) -> f32 {
    let n = x.len() as f32;
    let w = std::f32::consts::TAU * carrier_hz / SR;
    let (mut re, mut im) = (0.0f32, 0.0f32);
    for (k, &v) in x.iter().enumerate() {
        re += v * (w * k as f32).cos();
        im += v * (w * k as f32).sin();
    }
    re *= 2.0 / n;
    im *= 2.0 / n;
    let mut residual = 0.0f32;
    let mut total = 0.0f32;
    for (k, &v) in x.iter().enumerate() {
        let fit = re * (w * k as f32).cos() + im * (w * k as f32).sin();
        residual += (v - fit) * (v - fit);
        total += v * v;
    }
    (residual / total.max(1e-20)).sqrt()
}

/// Analog: the filter tracks the clock, so brightness is a consequence of the delay time
/// and not a setting. Nothing static reproduces this.
///
/// Measured from the fourth repeat on, not over the whole buffer. The damping sits in the
/// feedback path, so the first output tap is the input read straight back out and has not
/// been filtered at all; averaging it in swamped the effect and read 0.50 for everything.
fn analog_brightness_follows_the_delay_time() {
    println!("\n  Analog (BBD): brightness from the 4th repeat on, damping fixed at 9 kHz.");
    println!("    delay    cutoff asked   HF share off   on");
    let mut seed = 0x2468aceu32;
    let mut input = vec![0.0f32; (SR * 4.0) as usize];
    for v in input.iter_mut().take((SR * 0.02) as usize) {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *v = ((seed >> 8) as f32 / 8388608.0 - 1.0) * 0.5;
    }
    for ms in [50.0f32, 100.0, 200.0, 400.0] {
        let from = (SR * ms * 1e-3 * 3.5) as usize;
        let off = run(delay_with(Flavour::Analog, 0.0, ms, 0.7, 9_000.0), &input);
        let on = run(delay_with(Flavour::Analog, 1.0, ms, 0.7, 9_000.0), &input);
        println!(
            "    {ms:5.0} ms   {:9.0} Hz        {:.4}   {:.4}",
            dsp_core::controls::character::bbd_cutoff_hz(9_000.0, ms, 1.0),
            centroid(&off[from..]),
            centroid(&on[from..])
        );
    }
    println!("  Off, the reading does not move: damping is a static setting. On, it falls");
    println!("  with the delay time, because in a bucket brigade the time *is* the clock.");
}

/// Tape: what in-loop saturation actually buys.
///
/// Not growing distortion. A compressive shaper distorts in proportion to level, so a
/// *decaying* echo passes through it more linearly each repeat and relative distortion
/// falls — measured falling from 0.435 to 0.340 over six repeats, which is the opposite
/// of what this function originally claimed and printed underneath its own table.
///
/// What the placement really does is bound the loop. A nonlinearity inside the feedback
/// path cuts its own loop gain as level rises, so feedback at or past unity settles into
/// a saturated howl instead of diverging. That is the tape-delay behaviour worth having,
/// and a saturator after the delay cannot produce it at all.
fn tape_in_the_loop_makes_runaway_feedback_settle() {
    println!("\n\n  Tape: feedback at and past unity, saturator in the loop and after it.");
    println!("    feedback   in-loop peak   post peak");
    let ms = 150.0f32;
    let total = (SR * 6.0) as usize;
    let mut input = vec![0.0f32; total];
    let burst = (SR * 0.08) as usize;
    for (k, v) in input.iter_mut().enumerate().take(burst) {
        let env = (std::f32::consts::PI * k as f32 / burst as f32).sin();
        *v = (std::f32::consts::TAU * 500.0 * k as f32 / SR).sin() * env * 0.8;
    }
    let peak = |v: &[f32]| v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    // Damping wide open, so the loop gain is the feedback figure and not the feedback
    // figure minus a broadband filter loss. With tape's own damping in the way the loop
    // never reached unity and nothing built at all.
    for fb in [0.9f32, 1.0, 1.1, 1.3, 1.5] {
        let mut a = delay_with(Flavour::Tape, 1.0, ms, fb, 20_000.0);
        a.set_placement(Placement::InLoop);
        let mut b = delay_with(Flavour::Tape, 1.0, ms, fb, 20_000.0);
        b.set_placement(Placement::Post);
        let (pa, pb) = (peak(&run(a, &input)), peak(&run(b, &input)));
        println!("    {fb:8.2}   {pa:12.3}   {pb:9.3}");
    }
    let repeats = 6.0 / (ms * 1e-3);
    println!(
        "  For scale: a linear loop at 1.5 over {repeats:.0} repeats would reach {:.0e}.",
        1.5f32.powf(repeats)
    );
    println!("  In the loop the level settles wherever the saturator's gain reaches unity,");
    println!("  so feedback above 1 is a sustained howl and not a divergence. After the");
    println!("  delay the saturator bounds what you hear and does nothing to the loop, so");
    println!("  the engine holds that case at 0.995 and the column simply stops moving —");
    println!("  which is the clamp doing its job, not a runaway being survived.");
}

/// Digital: word length and sample rate, and what the amount axis asks for.
fn digital_walks_word_length_and_rate_together() {
    println!("\n\n  Digital: what the amount axis asks for, and what it costs.");
    println!("    amount   bits   hold   deadband");
    for k in 0..=4 {
        let t = k as f32 / 4.0;
        let s = CharacterSpine::new(Flavour::Digital, t).settings();
        let step = 2.0f32.powf(1.0 - s.bits);
        let db = 20.0 * step.max(1e-30).log10();
        println!(
            "    {t:6.2}   {:4.1}   {:4.2}x   {db:7.1} dBFS",
            s.bits, s.downsample
        );
    }
    println!("  The deadband is the price of truncating instead of rounding: a tail below");
    println!("  it stops rather than circulating forever. At 8 bits that is -42 dBFS.");
    println!("  Rounding instead left one step circulating for ever at any feedback");
    println!("  above 0.5, which is a limit cycle and not a reverb.");
}

fn main() {
    how_much_actually_folds_back();
    which_of_the_two_digital_noises_is_it();
    analog_brightness_follows_the_delay_time();
    tape_in_the_loop_makes_runaway_feedback_settle();
    digital_walks_word_length_and_rate_together();
    println!();
}

/// Reported from dogfooding: "digital character still has some late white noise that
/// stands out. expected artifact from bit reduction?"
///
/// There are two candidate sources and they are separable, so guessing is unnecessary.
/// Quantisation noise sits at a fixed amplitude regardless of signal level, so as a tail
/// decays the noise stays put and the ratio worsens — that part is authentic and is what
/// an 8-bit device does. Aliasing from the sample-rate reducer is a different matter: the
/// anti-alias filter is one pole, which is gentle, and whatever folds back recirculates.
fn which_of_the_two_digital_noises_is_it() {
    let sr = 48_000.0f32;

    // Band-splitting the output was the first attempt and it failed informatively: a
    // one-pole at 2 kHz leaves most of a 1 kHz tone in its own residual, so the "noise"
    // band read -47 dB for a clean 24-bit path with no decimation, identical to 8 bits.
    // It was measuring the signal. Subtracting the clean run instead isolates exactly
    // what the character block added, which is the thing being complained about.
    let render = |bits: f32, down: f32| -> Vec<f32> {
        let mut d = StereoDelay::new(sr, 2.0);
        d.set_times_ms(250.0, 250.0);
        d.set_feedback(0.72);
        d.set_damping_hz(16_000.0);
        d.set_placement(Placement::InLoop);
        d.character_mut().set_bits(bits);
        d.character_mut().set_downsample(down);
        d.character_mut().set_drive(0.0);
        let block = 512usize;
        let total = (sr * 4.0) as usize;
        let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
        let (mut ol, mut or_) = (vec![0.0f32; block], vec![0.0f32; block]);
        let mut out = Vec::new();
        let mut phase = 0.0f32;
        let mut k = 0usize;
        while out.len() < total {
            for j in 0..block {
                let v = if k < (sr * 0.05) as usize {
                    phase += std::f32::consts::TAU * 1_000.0 / sr;
                    phase.sin() * 0.7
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
    };

    let rms = |v: &[f32]| -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
    };

    let clean = render(24.0, 1.0);
    let win = (sr * 0.25) as usize;

    println!("\n\n  Digital noise, by source. What the block ADDS, found by subtracting a");
    println!("  clean run, in quarter-second windows as the tail decays.");
    println!("  Figures are the added signal relative to the clean tail, in dB.");
    println!("    t(s)   clean(dBFS)   12 bits   8 bits   down 3   down 4   Lo-Fi");
    let cases = [
        (12.0f32, 1.0f32),
        (8.0, 1.0),
        (24.0, 3.0),
        (24.0, 4.0),
        (11.2, 3.03),
    ];
    let rendered: Vec<Vec<f32>> = cases.iter().map(|(b, d)| render(*b, *d)).collect();
    for w in 1..8 {
        let (a, b) = (w * win, ((w + 1) * win).min(clean.len()));
        let base = rms(&clean[a..b]);
        print!(
            "    {:4.2}   {:9.1}  ",
            a as f32 / sr,
            20.0 * (base + 1e-30).log10()
        );
        for out in &rendered {
            let diff: Vec<f32> = (a..b).map(|i| out[i] - clean[i]).collect();
            let d = rms(&diff);
            print!(" {:8.1}", 20.0 * ((d + 1e-30) / (base + 1e-30)).log10());
        }
        println!();
    }
    println!("  A figure that climbs as the tail decays is noise standing still while the");
    println!("  signal falls, which is what bit reduction genuinely does. A figure that");
    println!("  climbs faster than the tail falls is something being recirculated.");
}

/// Aliasing on its own, with no loop and no ambiguity.
///
/// The decaying-tail measurement above cannot answer this: subtracting a clean run
/// measures *any* difference, and a steeper anti-alias filter legitimately darkens the
/// signal more, so it scores worse while sounding better. Aliasing needs a test that
/// only aliasing can pass.
///
/// Feed one tone above the fold point. Decimating by `F` folds everything above
/// `SR/(2F)` back down; a tone at `f` reappears at `|SR/F - f|`, which is a frequency
/// nothing else in the signal can produce. Measure there.
fn how_much_actually_folds_back() {
    let sr = 48_000.0f32;
    // Goertzel: one bin, no FFT, no windowing argument to have.
    let power_at = |x: &[f32], hz: f32| -> f32 {
        let w = std::f32::consts::TAU * hz / sr;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &v in x {
            let s0 = v + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0) / x.len() as f32
    };

    println!("\n\n  Aliasing alone: one tone above the fold point, through the character");
    println!("  block only - no delay, no feedback, nothing else that could make noise.");
    // The filter this replaced, reproduced here so the change can be judged rather
    // than asserted: one pole at the same corner, `a = exp(-pi/factor)`.
    let one_pole = |factor: f32, input_hz: f32, n: usize| -> Vec<f32> {
        let a = (-std::f32::consts::PI / factor).exp();
        let (mut z, mut hold, mut ph) = (0.0f32, 0.0f32, 0.0f32);
        let mut phase = 0.0f32;
        (0..n)
            .map(|_| {
                phase += std::f32::consts::TAU * input_hz / sr;
                z = phase.sin() * (1.0 - a) + z * a;
                if ph <= 0.0 {
                    hold = z;
                    ph += factor;
                }
                ph -= 1.0;
                hold
            })
            .collect()
    };

    println!("    factor   input    folds to    one pole    Butterworth   gain");
    for factor in [2.0f32, 3.0, 4.0, 8.0] {
        let effective = sr / factor;
        let input_hz = effective * 0.72;
        let folded = (effective - input_hz).abs();
        let mut c = Character::new();
        c.set_bits(24.0);
        c.set_drive(0.0);
        c.set_downsample(factor);
        let n = (sr * 1.0) as usize;
        let mut out = vec![0.0f32; n];
        let mut dry = vec![0.0f32; n];
        let mut phase = 0.0f32;
        for k in 0..n {
            phase += std::f32::consts::TAU * input_hz / sr;
            dry[k] = phase.sin();
            out[k] = c.process(0, dry[k]);
        }
        // Skip the filter's settling.
        let tail = &out[(sr * 0.2) as usize..];
        let alias = power_at(tail, folded);
        // Against the **input** tone, not the output fundamental. The filter is meant
        // to remove the fundamental, so using it as the reference rewards a filter for
        // doing its job by making the ratio look worse - the first version of this read
        // +6 to +8 dBc for exactly that reason.
        // Measured the same way as the alias, on the unprocessed input: a Goertzel's
        // scale depends on the block length, so a hand-written 0.5 here is not the same
        // units and made the suppression look 40-odd dB worse than it is.
        let reference = power_at(&dry[(sr * 0.2) as usize..], input_hz).max(1e-30);
        let old = one_pole(factor, input_hz, n);
        let old_alias = power_at(&old[(sr * 0.2) as usize..], folded);
        let (new_db, old_db) = (
            10.0 * (alias / reference).log10(),
            10.0 * (old_alias / reference).log10(),
        );
        println!(
            "    {factor:5.0}   {input_hz:6.0}     {folded:6.0}     {old_db:8.1}      {new_db:8.1}   {:5.1}",
            old_db - new_db
        );
    }
    println!("  Lower is better, and this is the number the anti-alias filter exists to");
    println!("  move. It is also the only one of these measurements that a steeper");
    println!("  filter cannot win by simply removing more signal.");
}
