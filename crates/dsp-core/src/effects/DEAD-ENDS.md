# effects: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### A pitch shifter instead of a detune pair

**The idea.** Micropitch and a shimmer are the same mechanism, so widen the range.

**Why it is closed.** The splice interval is `window / |1 - ratio|`, so at nine cents the pointer wraps about 190 times less often than at an octave. The block is cheap and artefact-free in its intended range and useless outside it: a shimmer is not a bigger number on the same control, it is where the artefact this design hides becomes the entire problem. A shifter worth shipping needs its own structure, not this one turned up.

**Re-run it with** `--bin cents`, `--bin ridge`.

### One shared phase, inverted, for the two detune sides

**The idea.** The two sides are mirror images, so drive them from one phase and invert.

**Why it is closed.** The downward rate is the reciprocal `1/r`, not the mirror `2-r`. The two agree to first order and diverge after: at 40 cents the downward side measured -40.90 against -40.00 asked. The sides run independent phases.

**Re-run it with** `--bin cents`.

### A second-order allpass section per phaser notch

**The idea.** One section per notch instead of two, with a `Q` setting how fast the phase swings.

**Why it is closed, for now.** The units worth copying are first-order cascades, and a `Q` is a control with no name in the vocabulary a phaser is asked for. Nothing measured rules it out; it is declined on the control surface rather than on the arithmetic.

**Re-open if** a phaser is wanted whose notches have a width control.

### Realising the swept allpass as a lattice for losslessness

**The idea.** The textbook reason to use a lattice is structural losslessness: a moving coefficient cannot make it gain level, which a direct form does not guarantee.

**Why the reasoning is wrong even though the choice is right.** Measured, the two realisations agree to three digits while the sweep stays under a few hertz. The direct form is a couple of per cent up by twenty and half again by fifty, and above a few hundred the lattice is the worse of the two, that regime being ring modulation rather than filtering. So the lattice is the right choice and the margin is one order of magnitude, not the several the claim reads like. A core test cannot see the difference at phaser rates, and `sweeping_the_break_does_not_move_the_level` says so rather than implying it checks the realisation.

**Re-run it with** `--bin phaser`.

### A mode switch, or a front end, for the harmonic tremolo

**The idea.** It needs a band split, and a band split is a second signal path.

**Why it is closed.** The split is complementary and reconstructs the input exactly, so a band offset of zero *is* the plain tremolo, bit for bit, at any crossover. A mode switch would be two code paths maintained to reach a setting one knob already reaches. `README.md` has the arithmetic.

**Re-run it with** `a_band_offset_of_zero_is_exactly_the_tremolo_it_was`.

### A separate Mix control on the ring modulator

**The idea.** Every other effect has one.

**Why it is closed.** Blending dry against wet at `m` gives `(1 - m depth) + m depth * c`, which is the same gain law at depth `m * depth`. A Mix knob would be a second name for Depth and a patch reachable two ways. `a_blend_against_the_dry_is_this_control_again` and `the_panel_offers_no_blend_because_depth_is_the_blend` hold it out.

**Re-run it with** those two tests.

### Grading the diffuser coefficients to get dispersion

**The idea.** Make the per-line diffuser count a runtime value and grade the coefficients across the cascade, and the network disperses.

**Why it is closed.** `SchroederAllpass` sets its phase by a delay length, so its notches sit evenly at `fs/M` and there are hundreds of them. Cascading more builds a denser comb, not a graded delay against frequency, so no cascade length reaches the target. It would also have made a compile-time constant every other front end shares into a runtime one, for nothing.

The grading itself was the wrong question twice over: in the structure that does work, every section shares one stretch and one coefficient, and the shape comes from the stretch.

**Re-run it with** `--bin groupdelay`, `--bin spring`.

### A cascade of plain lattice sections for dispersion

**The idea.** First-order allpass sections graded across the band do disperse.

**Why it is closed, and it cost a build.** They make the *wrong chirp*. A plain first-order allpass is monotonic across the band, so a cascade of them can only produce the second, descending, wideband chirp series, which sits at least 30 dB down. The main series ascends and has its group-delay maximum **at** the transition frequency, and an interior maximum is not a shape a monotonic section has at any length or coefficient. The build shipped and play-testing caught it: smeared, not springy, the characteristic chirp being absent.

**The method lesson.** Every figure taken for that build was real. The figure chosen was a *slope*, and both chirp series have a slope. "Does it disperse" was the wrong question; "which way, and where does the group delay peak" was the right one. The measurement agreed with the design and both were wrong together, which is the failure mode a measurement culture is least able to see. The test now asks for an interior maximum, which no amount of the old structure can fake.

**Re-run it with** `--bin spring`, `--bin groupdelay`.

### A longer dispersion cascade, or a lowpass, to fix the ringing transition

**The idea.** The transition band rings about 2.3 times as long as its neighbours under a sharp cascade. More sections lengthen the chirp, and the loop filter is already in the loop, so sweep its corner.

**Why it is closed.** Both reach the wrong quantity. Past 100 sections the chirp is longer than two thirds of the gap between echoes and what is bought is overlap, 128 sections adding one drip to 100's twenty-one. Sweeping the loop filter's corner from the transition to an octave above moved the drip count from 12 to 21 and moved the ring by less than half a decibel, because a lowpass changes how much is lost per trip and not how many trips happen. The coefficient is the control that reaches it, and `README.md` has the table.

**The general lesson.** A per-trip measurement and a per-second measurement disagree whenever the loop time depends on frequency, and only one of them is what the ear hears.

**Re-run it with** `--bin spring`.

### One spring tank, panned, because a tank has one pickup

**The idea.** Sum the input to one tank and pan its three springs apart, which is what a real tank does.

**Why it is closed.** True of a tank and wrong for this plugin. A guitar part is mono; summing and then spreading brings it back wide, which an amplifier does not do, and the width is the same picture whatever is played, because it comes from the spring placement rather than from the signal. Two tanks, one per channel, running identical lengths and never meeting: a mono source gives bit-identical outputs and a mono tail, a stereo source keeps its own image. It costs twice the springs, 950 ns a stereo frame, about 4.6 % of one core at 48 kHz, since the cascade is the expensive part.

**The lesson.** The first version was defensible on physical grounds and still wrong. "What does a real tank do" had a clean answer that did not settle the design; "what does a guitarist plugging into this expect" did. Both reasonings are legitimate, and the second outranks the first when they disagree.

**Re-run it with** `--bin spring`.

### A ceiling on the gain of voices fed back

**The idea.** Voices fed back into a network are a loop, so cap their gain below the network's gain on a held sine and the loop is under one.

**Why it is closed.** The network's gain on a held sine is not one figure. At its peaks it is 5 dB over the sine at a 0.3 s decay and 20.6 dB over at 20 s, before any band is lengthened, which adds to it. A cap safe at the long end is 20 dB down at the short end, where the voices would be inaudible. The bound that holds is on the lineage instead: each generation against the one before (`README.md`).

**Re-run it with** `--bin feedback`.
