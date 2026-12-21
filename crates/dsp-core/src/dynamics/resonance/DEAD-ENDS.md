# Dead ends, resonance

What has been tried or argued to a conclusion here, so nobody reaches for it again.

### A short-time transform instead of a filter bank

**The idea.** Analyse with an overlap-added real FFT, as oeksound soothe does. It is cheaper than a bank at high resolution, and the resolution is uniform.

**Why it is closed.** Three reasons, and the first is enough. A frame is latency, and a 2048-point window at 48 kHz is 21 ms of it on a plugin that reports none, which turns an analyser into a plugin-wide change. Second, `dsp-core` has no dependencies at all, so the transform would be new code in the one crate that exists to have none. Third, linear bins are the wrong bins: 23 Hz spacing is far finer than useful at 8 kHz and far coarser than useful at 60 Hz, so the output has to be re-binned to log frequency anyway, and the bank is that binning done once, in the filter, where it costs nothing extra.

The bank also agrees with `--bin ringing`, which already finds ringing modes offline with cascaded bandpasses, so the real-time figure and the measured one can be read against each other instead of being two methods that happen to be pointed at the same thing.

**Re-run it with** `--bin resonance`, which prints the bank's own calibration.

### A hold that is slow to rise and quick to fall

**The idea.** Give the persistence one-pole the asymmetry every other detector in `../` has: slow to accuse, quick to drop the charge. A resonance that stops should stop being reported at once.

**Why it is closed.** It biases every figure low, and worst exactly where the detector is working hardest. A band's excess fluctuates, with about `2 B T` independent samples behind each reading, and a hold that rises slowly and falls quickly settles toward the minimum of that fluctuation rather than its mean. Sharpening the bank lowers `B T`, so the bias grows with the sharpening and cancels the resolution it bought: the measured curve of prominence against sharpness was flat from sharpness 3 to 8 for this reason alone.

One time constant both ways settles on the mean. Nothing is lost by being slow to let go: a detector still naming a resonance 150 ms after it stopped has cost nobody anything, and a suppressor that wants to come off faster owns its own release, where the asymmetry belongs.

**Re-run it with** `--bin resonance`, the sensitivity table.

### A neighbourhood measured in bins

**The idea.** State the median window as a half-width in bins, which is what it is indexed by.

**Why it is closed.** It tangles the two dials it should be orthogonal to. The bank spaces its centres by one bandwidth, so a span in bins is already the same width in auditory terms at 100 Hz as at 10 kHz; but it is `sharpness` bins to the bandwidth, so a span in bins shrinks in hertz every time the bank is sharpened. With a fixed span of 8 bins, the figure for a Q=20 resonance *fell* from 11.8 dB at sharpness 2 to 8.9 dB at sharpness 8, which reads as a matched filter and is nothing of the kind: the reference window had narrowed onto the resonance's own skirt. In auditory bandwidths the same sweep is monotonic.

The general lesson is the one this folder keeps meeting. A setting whose unit is an index into another setting's output is not a setting, it is two.

**Re-run it with** `--bin resonance`, the sensitivity table across `--sharpness`.

### A mean for the local spectral envelope

**The idea.** A running mean is cheaper than a median and needs no sort.

**Why it is closed.** Argued rather than measured, and the argument is short. The bin being judged is inside its own window, so a mean lets a peak raise the reference it is measured against, and a resonance tall enough hides itself exactly when it matters most. A median cannot be moved by one member of its window. `--bin ringing` reached the same conclusion for the same reason.

### Narrowing the analysis span to work on a trouble band

**The idea.** A player who only wants to tame low mud should build the bank over 40 to 300 Hz and pay for nothing else.

**Why it is closed as the *only* way to do it.** The span is still a setting and still does this, but it is the wrong handle for the job, because a bin is judged against its neighbours and narrowing the span takes those neighbours away. The weakest judgement in the band then sits at exactly the frequency the band was narrowed to, which is the frequency the player cared about. `Sensitivity::focus_hz` restricts the verdict instead, costs nothing, and leaves every bin judged against the whole spectrum.

So: narrow the focus to choose what to act on, and narrow the span only to stop paying for bins nothing will ever act on.

### Subtracting the detection bank's own bands from the signal

**The idea.** The bank already produces a bandpass signal per bin. Scale each one by its cut and subtract it from the input, and the acting half is free: no second set of filters, and the finest resolution available, which is the detector's own 117 bins rather than 39 bells.

**Why it is closed.** The bank's centres are spaced by one bandwidth, which is exactly the spacing at which neighbouring bins overlap at their 3 dB points, so a signal in the overlap appears in two bands at once and summing the subtractions removes it twice. Reconstruction from an overlapping bank needs a correction, and that correction is a design problem of its own: the right weights depend on the cut depths of the neighbours, which change every block. The bank was also built as an analyser, so nothing about its phase was ever a consideration, and three cascaded bandpass sections per bin put a signal back with a phase nobody designed.

A cascade of bells has none of that. It is the product of its sections by construction, so there is nothing to reconstruct, and it is what every dynamic equaliser is built from.

**Re-run it with** `--bin suppress`, whose `worst` column is what a reconstruction error would show up in.

### A handful of bells that chase the flagged peaks

**The idea.** Four to eight dynamic bells that move to wherever the detector's strongest bands are, which is what a dynamic equaliser looks like and is a fifth of the filters.

**Why it is closed.** A bell whose centre moves while it is cutting is a notch sliding under the signal. Sweeping a resonant filter across held material is an effect with a name, and `../../effects/phaser/` is where this project keeps it on purpose. Avoiding it means smoothing the centre as well as the gain, and then a rule for when a band is allowed to jump to a new peak rather than crawl there, and then a rule for which of two peaks a band owns when they swap order. A fixed grid has none of those: the centres never move, so the only thing being smoothed is a gain, which is the thing dynamics processors have always smoothed.

The grid costs 39 bells where 8 would do, and the bench says that is 480 ns at the worst case and nothing at all when the material is clean, because a bell at rest is left out of the cascade. The general lesson is the one the folder keeps meeting: a setting whose value is an index into another setting's output is not a setting, and a filter whose *centre* is an index into the detector's output is the same mistake one level up.

**Re-run it with** `cargo bench -p dsp-bench --no-default-features --bench core -- resonance/suppress`.

### Oversampling, or a matched transform, to stop the bells cramping

**The idea.** A bell near Nyquist comes out far narrower than it was asked for, 20 % at 8 kHz and 67 % at 16 kHz on a 44.1 kHz rate. Run the cascade at twice the rate, or design through a transform that does not warp.

**Why it is closed.** The error has a closed form and costs one tangent to remove. The prototype whose edges land a wanted bandwidth apart after the bilinear transform satisfies `sin(w0) / 2Q = tan(wB / 2)`, so asking for the bandwidth instead of the Q is the whole fix; `magnitude::bandwidth_q` is four lines and the measured bandwidth error afterwards is zero at every frequency up to 0.73 of Nyquist. Oversampling would have added a resampler to the crate that exists to have no dependencies, latency or aliasing to trade off, and twice the filter cost, to fix something arithmetic already fixed.

Band-limiting the acting half was the other way out and is also unnecessary now, which is worth saying because it would have meant deciding what counts as an audible resonance at the top of the spectrum, and nothing here has to.

**Re-run it with** `a_bell_is_the_bandwidth_it_asked_for_right_up_to_two_thirds_of_nyquist`, which asserts both that the naive design is wrong and that the corrected one is not.

### Driving the amount from the bell-wide sidechain as well as the timing

The sidechain that times a gain is one bell wide, so the obvious economy is to take the
amount from it too and stop reading two banks. It does not work and cannot: a bin that
wide holds the resonance and the band around it together, so the figure it gives is the
band's loudness and not a peak's prominence. Measured, the cut on a 24 dB resonance fell
from 22.5 dB to 0.55. Prominence needs a bin narrower than the thing it is measuring, and
that is what the sharp bank is for. The split stands: magnitude from the sharp bank,
timing from the wide one.

### A fast release mode, as a switch

The release was slow because the gain was driven by the detector's held figure, and the
first shape proposed for the fix was a switch putting the suppressor into a quicker set of
time constants. ADR-0029 is the reason it is not here: a mode needs a structural reason
and not a convenient one. There was no second structure, only a second set of numbers, and
the honest fix was in the law instead. Splitting the drive signal and then re-flooring the
gain on the bell's own bandwidth did what the switch was for, to every setting of the dial
at once, and left nothing for a player to get wrong.

### A symmetric measure of how long a band has been sounding

The sustain law needs to know whether a band will not stop, and a one-pole over its
presence is the obvious way to ask. Symmetric, it answers a different question: a figure of
short notes energises its band again and again, so the measure accumulates through the
gaps and reads a palm-muted riff as a drone. Measured, it left 1.6 dB between a held
resonance and a brief one where the law asks for 6. The fall has to be much quicker than
the rise, half a second up against 80 ms down, and the asymmetry is what makes it a measure
of sustain rather than of density.

### A lookahead delay to cover the attack

The first onset after silence is about 96 ms, of which 11 is the gain moving and the rest
is the detector's persistence deciding the band is a resonance and not a transient. A
lookahead long enough to cover it would be 100 ms of latency on a plugin whose whole job
is one band, and it would buy only the first event of a passage: the flag stays up through
the troughs of a figure, so later bursts are caught in 27 ms. The persistence is also not
a lag to be hidden. It is the thing that keeps a drum hit from arming a bell, so delaying
the signal to act on it sooner is paying latency to act on a judgement that has not been
made yet.

### A parabola through three levels to place a partial

**The idea.** The usual spectral-peak interpolation: a parabola through the peak bin and its neighbours, in decibels against log frequency, and its vertex is the partial. It needs nothing but the levels and is what every analyser does.

**Why it is closed.** It assumes a response shape the bins do not have. Measured on a sine alone it reads 5 to 7 cents out at every band from 500 Hz up, 11.6 at 250 Hz and 51 at 63 Hz, against a bar of 5. The bins' responses are known exactly from their coefficients, so inverting them is no more expensive than fitting a guess, and reads within 0.6 cents from 125 Hz up.

**Re-run it with** `--bin partials`, the first table.

### Blending in the quieter neighbour's reading

**The idea.** One sinusoid gives the same root against either neighbour, so take both and blend them by the neighbours' powers, the quieter one being the one noise has moved further. A grid search over all three levels at once is the same idea done expensively.

**Why it is closed.** It trusts the far neighbour most exactly when the next partial has lifted it, and a tail of anything tonal is harmonic. Worst cents, blended against the louder neighbour alone:

| | blended | louder neighbour alone |
| --- | --- | --- |
| harmonic 6 of 82 Hz | 5.3 | 2.8 |
| harmonic 8 of 220 Hz | 5.4 | 1.9 |
| harmonic 8 of 440 Hz | 3.9 | 1.0 |
| a sine 14 dB under noise, 2, 4 and 8 kHz | 9.6, 12.0, 24.9 | 15.7, 19.7, 32.7 |
| settled inside 5 cents at 1 kHz | 10.7 ms | 42.7 ms |

The blend was better under broadband noise and quicker to settle, and both of those are real. Neither reaches the bar in that much noise, and the harmonic rows are the material the reading is for, so the simpler reading ships. `a_harmonic_tones_resolved_partials_are_each_read_at_their_own_frequency` fails under the blend.

**Re-open if** a reading is wanted for partials in heavy noise, where the blend's worst case was half the single neighbour's.

**Re-run it with** `--bin partials`, with the blend put back in `BinBank::sinusoid_hz`.

### A confidence figure from the levels, to say when two partials have read as one

**The idea.** Two partials inside one bin's skirts break the one-sinusoid model, and the reading is then 90 to 200 cents out with nothing to say so. A partial that fits badly should show it: the two neighbours' roots should disagree, or the far neighbour's level should miss where one sinusoid at the reading would put it.

**Why it is closed.** Neither separates good readings from bad. Pooled over a sine alone, a weak sine in noise, pairs of sines and a harmonic tone, the roots' spread reached 55.7 cents on readings within 5 cents of the truth and fell to 4.5 on readings more than 20 out; the level residual reached 14.9 dB on good readings and fell to 0.5 on bad. The bad readings with the smallest residuals are the instructive ones: two partials placed symmetrically about a bin give it and its neighbours exactly the levels one sinusoid between them would, so **no figure computed from three levels can tell the two cases apart**. The guard is the resolution itself, about three bins apart, which `README.md` states as a limit rather than a detection.

**Re-run it with** `--bin partials`, the confidence table, which reports the residual.
