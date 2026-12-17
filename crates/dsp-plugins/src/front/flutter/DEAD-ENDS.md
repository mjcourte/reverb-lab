# flutter: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what the plugin is and how to play it.

## Retracted

### Sweeping a compressor's release time

**The idea.** The plugin was asked for as modulation on a compressor's release time, and that is where the oscillator went first: one `Lfo` walking the release coefficient multiplicatively, in octaves rather than milliseconds, so the same gesture means the same thing at a 40 ms release and a 2 s one.

**Why it is closed.** `--bin flutter` measures the peak-to-peak spread of the output envelope over the settled part of a run against the same figure at zero depth. Across four programs, a full-depth sweep over four octaves of release earned:

```text
 steady 220 Hz           +0.05 dB
 steady 55 Hz            -0.09 dB
 bursts 220 Hz           -0.25 dB
 decays 220 Hz           -0.40 dB
```

Nothing, and twice slightly negative. Widening the range would not have helped, because the reason is structural: **release governs how fast gain reduction recovers, not where it is recovering to.** On material that recovers fully between events, which is most material, changing the release changes the journey and leaves the destination alone, and the destination is what the ear hears. On material that never recovers there is nothing for a release time to govern at all.

The same oscillator on the *threshold* earns between +5.48 dB and +8.23 dB on the same four programs at a 12 dB sweep, and it keeps the whole property the release sweep was reached for: a threshold means nothing to a signal that never crosses it, so a level sweep run under the threshold's lowest excursion measures as still, and the flutter grows with the gain reduction as the level comes up, 2.53 dB at 2.4 dB of reduction and 6.79 dB at 16. The control is kept, labelled honestly, because it is the obvious thing to try and the measurement needs something to point at.

**The general lesson.** The design claim survived and only its destination was wrong. **The destination of a modulator matters more than its depth, its rate or its shape**, and none of those three would have revealed the problem. Four octaves is an enormous sweep, and it was inaudible because it was pointed at a rate.

**Re-run it with** `--bin flutter`.
