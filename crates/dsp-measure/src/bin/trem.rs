//! The tremolo: what the gain law does, and where the two positions sit.
//!
//! The second table is the one worth having. A tremolo in front of a delay sends a pulsing
//! signal into it, and the repeat returns a delay time later still pulsing, so where that
//! lands against the tremolo's own cycle decides whether it deepens the pulse or fills its
//! troughs. How deep the pulse arrives is therefore a fact about the delay time, and the
//! ordering between two mix settings reverses inside one sweep.
//!
//! Measured through a `Tremolo` feeding an `Engine`, which is the Tremolo front end ahead
//! of a delay in a host and the only arrangement the suite ships. This bin exists because
//! the first test written for it asserted the wrong ordering and failed: 50 ms against an
//! 8 Hz tremolo is 0.4 of a period, which sits next to the null.
//!
//! The later tables are the Tremolo front end's. Four controls reach the oscillator
//! rather than one, and an amplifier sits behind it with no loop to be inside, so three
//! questions came up that only a figure answers: what the cycle costs in level once its
//! shape is no longer a sine, what the normalisation in `Lfo::set_bias` takes off the end
//! the bias leans away from, and how much of the depth a driven amplifier eats before the
//! listener hears it. The last of those is why the panel carries Character as something
//! the tremolo *does* rather than a colour behind it.

use dsp_core::controls::character::{CharacterSpine, Flavour};
use dsp_core::{Character, DensitySpine, Engine, Levels, Routing, Tremolo};
use dsp_measure::SAMPLE_RATE as SR;
use std::f32::consts::TAU;

const BLOCK: usize = 128;

/// Peak-to-trough swing of a signal's envelope, as a fraction of its peak, over the
/// second half so the delay and the network have filled.
fn pulse_depth(v: &[f32]) -> f32 {
    let w = (SR * 0.002) as usize;
    let env: Vec<f32> = v
        .chunks(w)
        .map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs())))
        .collect();
    let s = &env[env.len() / 2..];
    let hi = s.iter().fold(0.0f32, |m, &x| m.max(x));
    let lo = s.iter().fold(f32::MAX, |m, &x| m.min(x));
    if hi <= 0.0 {
        0.0
    } else {
        (hi - lo) / hi
    }
}

fn tone(len: usize) -> Vec<f32> {
    (0..len)
        .map(|k| 0.2 * (k as f32 * 400.0 * TAU / SR).sin())
        .collect()
}

/// The component alone, with no chain around it.
fn bare(depth: f32, rate: f32, phase_turns: f32) -> (f32, f32, f32) {
    let mut trem = Tremolo::new(SR);
    trem.set_depth(depth);
    trem.set_rate(rate);
    trem.set_stereo_phase(phase_turns);

    let len = (SR * 1.0) as usize;
    let (mut l, mut r) = (vec![1.0f32; len], vec![1.0f32; len]);
    for k in (0..len).step_by(BLOCK) {
        let n = BLOCK.min(len - k);
        let (a, b) = (&mut l[k..k + n], &mut r[k..k + n]);
        trem.process_in_place(a, b);
    }
    let lo = l.iter().fold(f32::MAX, |m, &x| m.min(x));
    let hi = l.iter().fold(f32::MIN, |m, &x| m.max(x));
    // Worst departure from a constant sum, which is what opposition means.
    let worst = l
        .iter()
        .zip(&r)
        .map(|(a, b)| (a + b - 1.0).abs())
        .fold(0.0f32, f32::max);
    (lo, hi, worst)
}

/// A tremolo in front of the engine, which is the Tremolo plugin ahead of a delay.
///
/// The suite ships the tremolo as its own front end over `dsp_core::Tremolo`, so this is
/// the only arrangement a player can reach: its output is the engine's input, and `mix`
/// decides how much pulsing dry sits beside the repeats it caused.
fn chain_depth(mix: f32, delay_ms: f32, rate: f32, late_level: f32) -> f32 {
    let mut trem = Tremolo::new(SR);
    trem.set_rate(rate);
    trem.set_depth(1.0);

    let mut e = Engine::new(SR, BLOCK, 1.0, 0.3);
    e.delays_mut()[0].set_times_ms(delay_ms, delay_ms);
    e.delays_mut()[0].snap_times();
    e.delays_mut()[0].set_feedback(0.5);
    e.delays_mut()[0].set_crossfeed(0.0);
    e.late_mut().set_t60(1.0);
    DensitySpine::new(0.5).apply_to(e.late_mut());
    e.set_levels(Levels {
        input_to_delay: 1.0,
        input_to_reverb: 1.0,
        delay_level: 1.0,
        mix,
        late_level,
        ..Levels::default()
    });
    let routing = Routing::default();

    let input = tone((SR * 1.0) as usize);
    let mut out = Vec::with_capacity(input.len());
    let (mut ol, mut or) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    for chunk in input.chunks(BLOCK) {
        let n = chunk.len();
        let (mut tl, mut tr) = (chunk.to_vec(), chunk.to_vec());
        trem.process_in_place(&mut tl, &mut tr);
        e.process(&routing, &tl, &tr, &mut ol[..n], &mut or[..n]);
        out.extend_from_slice(&ol[..n]);
    }
    pulse_depth(&out)
}

/// Walk one cycle of the oscillator and report what the gain does across it.
///
/// Through the component's own two halves, as the panel's scope is, so a figure here and
/// a curve on screen cannot drift apart.
fn cycle(depth: f32, shape: f32, skew: f32, bias: f32) -> (f32, f32, f32) {
    let rate = 4.0;
    let mut trem = Tremolo::new(SR);
    trem.set_rate(rate);
    trem.set_depth(depth);
    trem.set_shape_axis(shape);
    trem.set_skew(skew);
    trem.set_bias(bias);
    let mut lfo = *trem.lfo();

    let n = (SR / rate) as usize;
    let (mut sum, mut lo, mut hi) = (0.0f64, f32::MAX, f32::MIN);
    for _ in 0..n {
        let g = trem.gain_for(lfo.value_offset(0.0));
        sum += g as f64;
        lo = lo.min(g);
        hi = hi.max(g);
        lfo.advance(1);
    }
    ((sum / n as f64) as f32, lo, hi)
}

/// The front end's chain with no delay under it: oscillator, then amplifier, then the
/// medium's own loss. The same three steps `front::tremolo` takes, in the same order.
fn through_medium(depth: f32, flavour: Option<Flavour>, amount: f32, level: f32) -> Vec<f32> {
    let mut trem = Tremolo::new(SR);
    trem.set_rate(4.0);
    trem.set_depth(depth);

    let spine = match flavour {
        Some(f) => CharacterSpine::new(f, amount),
        None => CharacterSpine::new(Flavour::Digital, 0.0),
    };
    let mut character = Character::with_sample_rate(SR);
    let settings = spine.apply_to_block(&mut character);
    let medium_hz = 20_000.0 * settings.damping_scale;
    let mut medium = dsp_core::OnePoleLp::new(medium_hz, SR);
    let on = (!character.is_bypassed(), medium_hz < 20_000.0);

    let len = (SR * 1.0) as usize;
    // Scaled, because every stage in the block is normalised to pass a quiet signal
    // unchanged: how much a saturator does is a fact about the level hitting it, not
    // only about the drive.
    let input: Vec<f32> = tone(len).iter().map(|x| x * level / 0.2).collect();
    let (mut l, mut r) = (input.clone(), input.clone());
    for k in (0..len).step_by(BLOCK) {
        let n = BLOCK.min(len - k);
        let (a, b) = l.split_at_mut(k + n);
        let _ = b;
        trem.process_in_place(&mut a[k..], &mut r[k..k + n]);
    }
    for x in l.iter_mut() {
        if on.0 {
            *x = character.process(0, *x);
        }
        if on.1 {
            *x = medium.process(*x);
        }
    }
    l
}

/// Worst sample-for-sample departure, which is how the front end's own distinctness check
/// decides two media are not the same medium.
fn worst(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()))
}

fn main() {
    println!("The gain law, on a unit signal (one second, 128-sample blocks)\n");
    println!("  depth   rate     floor    peak");
    for &(d, r) in &[
        (0.0f32, 4.0f32),
        (0.25, 4.0),
        (0.5, 4.0),
        (0.75, 4.0),
        (1.0, 4.0),
        (1.0, 0.5),
        (1.0, 20.0),
    ] {
        let (lo, hi, _) = bare(d, r, 0.0);
        println!("  {d:5.2}   {r:5.2}   {lo:6.4}  {hi:6.4}");
    }

    println!("\nStereo phase: worst departure of (L + R) from a constant\n");
    println!("  turns   departure");
    for &p in &[0.0f32, 0.125, 0.25, 0.375, 0.5] {
        let (_, _, worst) = bare(1.0, 4.0, p);
        println!("  {p:5.3}   {worst:9.5}");
    }

    let rate = 8.0f32;
    let period_ms = 1_000.0 / rate;
    println!(
        "\nThe tremolo feeding the delay, at {rate} Hz (one period = {period_ms:.1} ms),\n\
         depth 1.0. Envelope depth of the output: 0 is steady, 1 reaches silence.\n\
         `mix` is how much pulsing dry sits beside the repeats it caused: at 1.0 the\n\
         repeats are alone, at 0.5 the dry is under them.\n"
    );
    for &late in &[0.0f32, 1.0] {
        let what = if late == 0.0 {
            "delay only"
        } else {
            "delay and network"
        };
        println!("  {what}:");
        println!("    delay      periods    mix 1.0    mix 0.5");
        for mult in [0.25f32, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
            let d = period_ms * mult;
            let sent = chain_depth(1.0, d, rate, late);
            let both = chain_depth(0.5, d, rate, late);
            let null = if mult.fract() == 0.5 { "  <- null" } else { "" };
            println!("    {d:7.2} ms  {mult:5.2}      {sent:.3}      {both:.3}{null}");
        }
        println!();
    }

    println!(
        "The cycle's own level, at depth 1.0. `mean` is the average gain over one cycle,\n\
         which is the line the panel's scope draws across its box; `floor` and `peak` are\n\
         the ends the cycle actually reaches.\n"
    );
    println!("  what                     mean    floor    peak");
    for &(what, shape, skew, bias) in &[
        ("sine", 0.0f32, 0.0f32, 0.0f32),
        ("triangle", -1.0, 0.0, 0.0),
        ("square", 1.0, 0.0, 0.0),
        ("sine, skew +0.9", 0.0, 0.9, 0.0),
        ("sine, skew -0.9", 0.0, -0.9, 0.0),
        ("sine, bias +0.8", 0.0, 0.0, 0.8),
        ("sine, bias -0.8", 0.0, 0.0, -0.8),
        ("square, bias +0.8", 1.0, 0.0, 0.8),
    ] {
        let (mean, lo, hi) = cycle(1.0, shape, skew, bias);
        println!("  {what:22}  {mean:6.4}  {lo:6.4}  {hi:6.4}");
    }

    println!(
        "\nWhat bias costs at the far end. The excursion is never widened, so the\n\
         normalisation that keeps that promise pulls in whichever end the bias leans away\n\
         from: biased open the cycle keeps unity and gives up silence, biased shut it does\n\
         the reverse. Neither is a fault, and a tremolo biased open that still went fully\n\
         silent would be the one with the bug in it.\n"
    );
    println!("   bias     mean    floor    peak");
    for &b in &[-1.0f32, -0.8, -0.5, -0.25, 0.0, 0.25, 0.5, 0.8, 1.0] {
        let (mean, lo, hi) = cycle(1.0, 0.0, 0.0, b);
        println!("  {b:5.2}   {mean:6.4}  {lo:6.4}  {hi:6.4}");
    }

    println!(
        "What the amplifier does to the pulse. Written first as \"what the amplifier\n\
         eats\", on the reasoning that a saturator flattens the loud half of the cycle and\n\
         so must shrink the depth. At full depth it does not, and the reason is arithmetic:\n\
         the trough is silence, a saturator cannot lift silence off zero, and the ratio of\n\
         peak to trough is therefore whatever it was. What it does do is lift the middle of\n\
         the travel, so a cycle short of full depth arrives shallower than it was asked\n\
         for. The figure is envelope depth, 0 steady and 1 reaching silence.\n"
    );
    println!("  medium        character    d 0.25    d 0.50    d 1.00");
    for &(name, flavour) in &[
        ("Clean", None),
        ("BBD", Some(Flavour::Analog)),
        ("Dig", Some(Flavour::Digital)),
        ("Tape", Some(Flavour::Tape)),
        ("Tube", Some(Flavour::Tube)),
        ("Solid", Some(Flavour::SolidState)),
    ] {
        for amount in [0.0f32, 0.5, 1.0] {
            if flavour.is_none() && amount > 0.0 {
                continue;
            }
            print!("  {name:12}  {amount:9.2}");
            for depth in [0.25f32, 0.5, 1.0] {
                let heard = pulse_depth(&through_medium(depth, flavour, amount, 0.5));
                print!("{heard:10.3}");
            }
            println!();
        }
    }

    println!(
        "\nDo the media still measure apart with no delay line under them? A bucket\n\
         brigade's clock coupling and its register's wobble both live on the line, so the\n\
         Analog flavour arrives here with two of its four facts missing. The front end\n\
         offers it anyway, on the strength of this table; the figure is the worst\n\
         sample-for-sample departure at full character, and the test beside the panel\n\
         wants every pair above 0.01.\n\n\
         Read the two tables together rather than either alone. Every stage in the block\n\
         is normalised to pass a quiet signal unchanged, so how far apart two media\n\
         measure is a fact about the level hitting them: the two amplifiers are the pair\n\
         this bites hardest, and at a peak of 0.2 the transistor is within 0.004 of a\n\
         wire. That is not a flavour that has collapsed, it is a clipper with nothing to\n\
         clip, and the honest statement of the front end's claim names a level.\n"
    );
    let media: Vec<(&str, Option<Flavour>)> = vec![
        ("Clean", None),
        ("BBD", Some(Flavour::Analog)),
        ("Dig", Some(Flavour::Digital)),
        ("Tape", Some(Flavour::Tape)),
        ("Tube", Some(Flavour::Tube)),
        ("Solid", Some(Flavour::SolidState)),
    ];
    for level in [0.2f32, 0.5, 0.9] {
        println!("  at a peak of {level}:");
        // Depth zero, so what is compared is the medium and not the cycle through it.
        let outs: Vec<Vec<f32>> = media
            .iter()
            .map(|&(_, f)| through_medium(0.0, f, 1.0, level))
            .collect();
        print!("  {:8}", "");
        for (name, _) in &media {
            print!("{name:>9}");
        }
        println!();
        for (i, (name, _)) in media.iter().enumerate() {
            print!("  {name:8}");
            for j in 0..media.len() {
                if i == j {
                    print!("        -");
                } else {
                    print!("{:9.4}", worst(&outs[i], &outs[j]));
                }
            }
            println!();
        }
        println!();
    }
}
