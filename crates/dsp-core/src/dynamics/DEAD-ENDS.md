# dynamics: closed ideas

Ideas tried or argued through to a conclusion, with the measurement that closed them. `README.md` is what is here and how it works.

### A mode switch between gate and expander

**The idea.** Hardware splits the two, so offer the same switch.

**Why it is closed.** The ratio already spans both: 1:1 is a wire and by 8:1 the curve reaches the range floor within a few decibels of the threshold. The switch would name regions of a knob the player is already holding, which ADR-0029 wants a structural obstruction for.

**Re-run it with** `--bin gate`.

### Attenuating to silence at the gate's range floor

**The idea.** A gate should gate, so take the closed state to zero.

**Why it is closed.** 40 dB down already reads as a gate, and cutting to silence reads as a fault. The range control stops where the effect stops improving.

### Keying a ducker on the wet signal

**The idea.** The thing being ducked is the wet, so measure the wet.

**Why it is closed.** A detector on its own output follows its own decay, so what it produces is a decay control written the hard way: it shortens the tail instead of opening room when the source stops, which is the entire effect. Keyed on the *input* rather than on the dry output it also still works at a mix of 100 % on a send, where there is no dry to be heard but there is still a source.

### An attack control on the duck

**The idea.** Every other dynamics block has one.

**Why it is closed.** The point is to clear room at the instant the source arrives, so a slow attack leaves the wet loudest during exactly the transient that needed the room. The setting would exist only to switch the effect off during the part that matters.

**The method lesson.** This is a claim about the code that the obvious tests do not check, because they all let the detector settle before reading it: giving the detector a 5 ms attack left every one of them passing. `the_duck_engages_on_the_very_first_sample_of_the_source` exists for that mutation, and the header's claim is only true because of it.

### Pre-delay as the swell's destination

**The idea.** A swelling attack is a reverb that arrives late, so drive the pre-delay.

**Why it is closed.** Pre-delay is a read position in a delay line, so moving it while audio is flowing is a Doppler shift: an envelope-driven pre-delay retunes the reverb on every transient. Driving the decay has no such artefact and is also the effect actually described, a tail that opens out after the note rather than one that arrives late.

### Calling the swell Bloom

**The idea.** It blooms, and Bloom is the better word.

**Why it is closed.** `regions` already has a landmark called Bloom, sparse early and dense late, and the editor shows the region map and this panel at the same time. That landmark is a fixed shape in the density space reachable by moving Density and Size; this is an envelope following the input, and no coordinate corresponds to it. One word for both invites exactly the wrong inference.

## Retracted

### A guard that measures one member of a set it assumes are equal

A panic path came out of the gate work. `send_r`, `din_l` and `din_r` were sized once at construction and never added to the resize list, while the guard in `process` measured only `dry_l`. A host negotiating a block over 16384 passed the guard and indexed off the end, which is a panic on the audio thread and against this crate's rules.

Fixed both ways: every buffer is on the list, and the guard takes the **shortest** buffer, so a future omission refuses the block instead of crashing. The sizing was extracted into its own function so a test could reach it at all, `activate` needing a host context.

The general lesson is the second fix, not the first.
