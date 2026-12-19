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
