//! Each character flavour measured on the signature that distinguishes it.
//!
//! A flavour is a choice and not a position on an axis, because each medium has blocks
//! the others do not, so none of the five would show up in the others' table
//! (`dsp-core/src/controls/character/README.md`).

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

/// Tape: what in-loop saturation buys, which is a bounded loop and not more distortion.
///
/// A nonlinearity inside the feedback path cuts its own loop gain as level rises, so
/// feedback at or past unity settles into a saturated howl instead of diverging. A
/// saturator after the delay cannot do that. The distortion claim it replaced is in
/// `dsp-core/src/controls/character/DEAD-ENDS.md`.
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
    // Damping wide open, so the loop gain is the feedback figure alone. With tape's own
    // damping in the way the loop never reached unity and nothing built.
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
    every_device_measures_differently_from_every_other();
    how_much_actually_folds_back();
    which_of_the_two_digital_noises_is_it();
    analog_brightness_follows_the_delay_time();
    the_companders_noise_goes_down_with_the_signal();
    tape_in_the_loop_makes_runaway_feedback_settle();
    only_tapes_transfer_loop_is_rate_independent();
    digital_walks_word_length_and_rate_together();
    the_two_amplifiers_differ_in_order_and_in_recovery();
    println!();
}

/// Late noise in the digital flavour has two candidate sources, and they separate.
///
/// Quantisation noise sits at a fixed amplitude, so a decaying tail leaves it behind and
/// the ratio worsens, which is what an 8-bit device does. Aliasing from the sample-rate
/// reducer is the other, and it recirculates.
fn which_of_the_two_digital_noises_is_it() {
    let sr = 48_000.0f32;

    // Subtracting a clean run, so the figure is what the block added and nothing else.
    // Band-splitting measured the signal instead: `../../DEAD-ENDS.md`.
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

/// Aliasing on its own, with no loop.
///
/// Subtracting a clean run measures any difference, and a steeper anti-alias filter
/// darkens the signal more, so it scores worse while sounding better. Aliasing needs a
/// test only aliasing can pass. Decimating by `F` folds everything above `SR/(2F)` back
/// down, so a tone at `f` reappears at `|SR/F - f|`, a frequency nothing else here can
/// produce. Measure there.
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
    // One pole at the same corner, `a = exp(-pi/factor)`, as the column to beat.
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
        // Against the input tone, not the output fundamental, which the filter is meant
        // to remove. Measured the same way as the alias: a Goertzel's scale depends on
        // the block length, so a hand-written 0.5 would not be the same units.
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

/// A sine at `hz`, amplitude `level`, through one device's blocks alone.
///
/// The block and not the delay, because harmonics of a recirculating tone are harmonics
/// of a tone plus harmonics of every earlier repeat's harmonics, and the orders cannot be
/// separated once they have gone round twice. What the stage does to one pass is the thing
/// the stages differ in.
fn through_the_blocks(flavour: Flavour, amount: f32, hz: f32, level: f32, n: usize) -> Vec<f32> {
    let s = CharacterSpine::new(flavour, amount).settings();
    let mut c = Character::with_sample_rate(SR);
    c.set_drive(s.drive);
    c.set_bits(s.bits);
    c.set_downsample(s.downsample);
    c.set_rounding(s.rounding);
    c.set_dither(s.dither);
    c.set_antialias(s.antialias);
    c.set_hysteresis(s.hysteresis);
    c.set_companding(s.companding);
    c.set_valve(
        s.valve_kind
            .unwrap_or(dsp_core::controls::character::ValveKind::Tube),
        s.valve,
    );
    (0..n)
        .map(|k| {
            c.process(
                0,
                level * (std::f32::consts::TAU * hz * k as f32 / SR).sin(),
            )
        })
        .collect()
}

/// One bin of a DFT, as an amplitude.
fn bin_amplitude(x: &[f32], hz: f32) -> f32 {
    let w = std::f32::consts::TAU * hz / SR;
    let (mut re, mut im) = (0.0f32, 0.0f32);
    for (k, &v) in x.iter().enumerate() {
        re += v * (w * k as f32).cos();
        im += v * (w * k as f32).sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f32
}

/// The area the transfer curve encloses over one cycle, per unit amplitude squared.
///
/// Trapezoidal: the rectangle rule's discretisation bias is the same order and sign as
/// the effect, so a memoryless stage reads as hysteretic
/// (`dsp-core/src/controls/character/DEAD-ENDS.md`).
fn loop_area(flavour: Flavour, hz: f32, amplitude: f32) -> f32 {
    let period = (SR / hz).round() as usize;
    // A fixed time, not a fixed number of cycles: four cycles is 200 ms at 20 Hz and
    // 2 ms at 2 kHz, either side of these envelope followers' time constants, so a cycle
    // count reads a half-charged envelope at the top of the sweep.
    let settle = ((SR * 0.4) / period as f32).ceil() as usize;
    let out = through_the_blocks(flavour, 1.0, hz, amplitude, period * (settle + 1));
    let (mut prev_x, mut prev_y) = (0.0f32, 0.0f32);
    let mut area = 0.0f32;
    for (k, &y) in out.iter().enumerate() {
        let x = amplitude * (std::f32::consts::TAU * hz * k as f32 / SR).sin();
        if k >= period * settle {
            area += 0.5 * (y + prev_y) * (x - prev_x);
        }
        prev_x = x;
        prev_y = y;
    }
    area / (amplitude * amplitude)
}

/// All five devices, side by side, on the metrics that separate them.
///
/// `no_two_flavours_sound_the_same_at_full_amount` asserts the same claim through the
/// assembled delay and only has to catch a collapse; this is where the figures live.
fn every_device_measures_differently_from_every_other() {
    println!("\n\n  Every device at full amount, on the metrics that separate them.");
    println!("  H2/H3 are a 220 Hz sine at 0.9 through the blocks only, in dBc.");
    println!("  Loop area hints at memory; alias is a tone 2.6x over the decimator's");
    println!("  corner, folded back, in dB, and '-' means the device has no decimator.");
    println!();
    println!("    device        H2      H3    loop area    alias       added");
    let n = 1 << 15;
    for flavour in Flavour::ALL {
        let out = through_the_blocks(flavour, 1.0, 220.0, 0.9, n);
        let settled = &out[4096..];
        let f1 = bin_amplitude(settled, 220.0).max(1e-20);
        let h2 = 20.0 * (bin_amplitude(settled, 440.0) / f1).max(1e-12).log10();
        let h3 = 20.0 * (bin_amplitude(settled, 660.0) / f1).max(1e-12).log10();
        let area = loop_area(flavour, 100.0, 0.5);
        // Found by subtracting the input, not by band-splitting: a filter's colour is
        // not noise, and a band split reads it as if it were.
        let added = {
            let quiet = through_the_blocks(flavour, 1.0, 220.0, 0.01, n);
            let ref_rms = 0.01 / 2.0f32.sqrt();
            let d: f32 = quiet[4096..]
                .iter()
                .enumerate()
                .map(|(k, &y)| {
                    let x = 0.01 * (std::f32::consts::TAU * 220.0 * (k + 4096) as f32 / SR).sin();
                    (y - x) * (y - x)
                })
                .sum::<f32>()
                / (n - 4096) as f32;
            20.0 * (d.sqrt() / ref_rms).max(1e-12).log10()
        };
        let s = CharacterSpine::new(flavour, 1.0).settings();
        let alias = if s.downsample > 1.0 {
            let fold = SR / s.downsample;
            let tone = 1.3 * SR / s.downsample;
            let folded = (fold - tone).abs();
            let out = through_the_blocks(flavour, 1.0, tone, 0.5, n);
            20.0 * (bin_amplitude(&out[4096..], folded) / 0.5)
                .max(1e-12)
                .log10()
        } else {
            f32::NAN
        };
        let alias = if alias.is_nan() {
            "      -".to_string()
        } else {
            format!("{alias:7.1}")
        };
        println!(
            "    {:<12} {h2:6.1}  {h3:6.1}   {area:9.4}  {alias}   {added:9.1}",
            format!("{flavour:?}")
        );
    }
    println!();
    println!();
    println!("  Read down the columns, not across. Tube leads on H2 by 30 dB over Solid");
    println!("  State and Solid State leads on H3, which is single-ended against push-pull");
    println!("  and not a voicing. Digital is the only row with an alias figure at all,");
    println!("  because it is the only one with a clock to alias against. 'Added' is");
    println!("  whatever the blocks put on a quiet sine that was not in it: grain for");
    println!("  Digital, the hysteresis lag for Tape, the register's floor for Analog.");
    println!();
    println!("  The loop-area column is a hysteresis *hint* and not a proof — any memory");
    println!("  in the path encloses an area, a filter's phase shift included. See the");
    println!("  rate-independence table below, which is the measurement that separates a");
    println!("  hysteron from a lowpass.");
}

/// Hysteresis is a claim no waveshaper can pass: a transfer curve enclosing an area.
///
/// An enclosed area alone does not single one out, because a minimum-phase filter also
/// puts the output out of step with the input, so the decimator's lowpass and the valve's
/// coupling capacitor both read as memory. What separates them is how the area moves with
/// frequency: a lowpass's phase lag grows with frequency and a highpass's shrinks, so a
/// filter's area has a slope and a rate-independent hysteron's has none. One frequency
/// says something here has memory; three say which kind
/// (`dsp-core/src/controls/character/DEAD-ENDS.md`).
fn only_tapes_transfer_loop_is_rate_independent() {
    println!("\n\n  Hysteresis: the area the transfer curve encloses over one cycle, per");
    println!("  unit amplitude squared, at 0.5 amplitude. Any memory in the path shows up");
    println!("  here, filters included — the column to read is the slope, not the value.");
    println!();
    println!("    frequency      Analog      Tape   Digital      Tube  SolidState");
    for hz in [20.0f32, 100.0, 500.0, 2000.0] {
        print!("    {hz:8.0} Hz");
        for flavour in Flavour::ALL {
            print!("  {:9.4}", loop_area(flavour, hz, 0.5));
        }
        println!();
    }
    println!();
    println!("  Digital's area grows with frequency: that is the decimator's lowpass, whose");
    println!("  phase lag does. The two amplifiers' shrink: that is the coupling capacitor,");
    println!("  a highpass, whose phase lead does. Tape's is near enough flat, which is");
    println!("  what a rate-independent hysteron looks like and what no filter can imitate.");
    println!();
    println!("  Then the same area against amplitude, at 100 Hz, which is the second claim:");
    println!();
    println!("    amplitude      Analog      Tape   Digital      Tube  SolidState");
    for amplitude in [0.8f32, 0.4, 0.1, 0.02] {
        print!("    {amplitude:9.3}");
        for flavour in Flavour::ALL {
            print!("  {:9.4}", loop_area(flavour, 100.0, amplitude));
        }
        println!();
    }
    println!();
    println!("  Tape's column is near enough constant down the rows, so the loops are");
    println!("  self-similar: a decaying tail keeps the same loop shape all the way down");
    println!("  instead of walking into a gate. A fixed-width hysteron would read large at");
    println!("  0.8 and swallow 0.02 whole, which is the quantiser's deadband again and");
    println!("  worse, because the width would scale with the Character knob.");
}

/// What separates two amplifiers, measured rather than described.
fn the_two_amplifiers_differ_in_order_and_in_recovery() {
    println!("\n\n  Tube against Solid State. Harmonic order first, from a 220 Hz sine.");
    println!();
    println!("    device        drive      H2      H3      H4      H5");
    for flavour in [Flavour::Tube, Flavour::SolidState] {
        for drive in [0.4f32, 0.7, 1.0] {
            let out = through_the_blocks(flavour, drive, 220.0, 0.9, 1 << 15);
            let settled = &out[4096..];
            let f1 = bin_amplitude(settled, 220.0).max(1e-20);
            let h = |m: f32| 20.0 * (bin_amplitude(settled, 220.0 * m) / f1).max(1e-12).log10();
            println!(
                "    {:<12} {drive:6.2}  {:6.1}  {:6.1}  {:6.1}  {:6.1}",
                format!("{flavour:?}"),
                h(2.0),
                h(3.0),
                h(4.0),
                h(5.0)
            );
        }
    }
    println!();
    println!("  A single-ended stage keeps its even orders and a push-pull one cancels");
    println!("  them. That is the whole of what 'warmer' means here and it is two numbers.");

    println!("\n  Then recovery: the gain for a quiet probe after a loud passage, by when.");
    println!("  Rendered twice, with the probe and with silence, and subtracted — the");
    println!("  coupling capacitor is also draining after the burst, and that transient is");
    println!("  fifteen times the probe, so an unsubtracted reading measures the capacitor.");
    println!();
    println!("    time after burst     Tube   SolidState");
    let probe = 0.02f32;
    let tail = (SR * 0.2) as usize;
    let responses: Vec<Vec<f32>> = [Flavour::Tube, Flavour::SolidState]
        .iter()
        .map(|&flavour| {
            let render = |level: f32| -> Vec<f32> {
                let s = CharacterSpine::new(flavour, 1.0).settings();
                let mut c = Character::with_sample_rate(SR);
                c.set_valve(s.valve_kind.unwrap(), s.valve);
                for k in 0..(SR * 0.05) as usize {
                    c.process(
                        0,
                        0.9 * (std::f32::consts::TAU * 400.0 * k as f32 / SR).sin(),
                    );
                }
                (0..tail)
                    .map(|k| {
                        c.process(
                            0,
                            level * (std::f32::consts::TAU * 400.0 * k as f32 / SR).sin(),
                        )
                    })
                    .collect()
            };
            let with = render(probe);
            let without = render(0.0);
            with.iter().zip(&without).map(|(a, b)| a - b).collect()
        })
        .collect();
    let window = (SR * 0.005) as usize;
    for w in 0..8 {
        let (a, b) = (w * window, (w + 1) * window);
        print!("    {:12.1} ms  ", a as f32 / SR * 1000.0);
        for r in &responses {
            let si: f32 = (a..b)
                .map(|k| {
                    let x = probe * (std::f32::consts::TAU * 400.0 * k as f32 / SR).sin();
                    x * x
                })
                .sum();
            let so: f32 = r[a..b].iter().map(|y| y * y).sum();
            print!("  {:9.2} dB", 20.0 * (so / si).max(1e-24).sqrt().log10());
        }
        println!();
    }
    println!();
    println!("  A valve stage is still down several decibels tens of milliseconds later,");
    println!("  because a charged coupling capacitor takes that long to drain through the");
    println!("  grid leak. The transistor column reads exactly zero, and the reason is");
    println!("  worth stating: at this drive its threshold is still at 0.25, so a 20 mV");
    println!("  probe never leaves the straight part of the curve at all, and its own");
    println!("  0.5 ms recovery is inside the first window either way. In the feedback");
    println!("  loop the valve's shift accumulates across repeats, which is the point of");
    println!("  it.");
}

/// Why a bucket brigade has a compander, and what that does to its noise.
fn the_companders_noise_goes_down_with_the_signal() {
    println!("\n\n  Companding: what the register's noise does as the signal falls.");
    println!("  Digital is the control. Quantisation noise is a fixed amplitude, so it");
    println!("  stands still while a tail decays and the figure climbs; a companded floor");
    println!("  is multiplied by the expander's envelope, so it falls with the tail.");
    println!();
    println!("    signal level     Analog     Digital");
    for level in [0.5f32, 0.1, 0.02, 0.004] {
        print!("    {level:12.3}");
        for flavour in [Flavour::Analog, Flavour::Digital] {
            let n = 1 << 15;
            let out = through_the_blocks(flavour, 1.0, 220.0, level, n);
            let d: f32 = out[8192..]
                .iter()
                .enumerate()
                .map(|(k, &y)| {
                    let x = level * (std::f32::consts::TAU * 220.0 * (k + 8192) as f32 / SR).sin();
                    (y - x) * (y - x)
                })
                .sum::<f32>()
                / (n - 8192) as f32;
            // Absolute, not relative: the question is whether the floor moves at all.
            print!("   {:8.1}", 20.0 * d.sqrt().max(1e-12).log10());
        }
        println!();
    }
    println!();
    println!("  The Analog column tracks the signal down almost exactly: 45.7 dB of floor");
    println!("  for 42 dB of signal. The Digital column falls only 25 dB over the same");
    println!("  span, so relative to what is left its grain has risen 17 dB — which is");
    println!("  what the dogfooding note about late white noise was hearing, and what an");
    println!("  8-bit device genuinely does. The compander is the whole difference, and");
    println!("  it is why every bucket brigade ever sold had one.");
}
