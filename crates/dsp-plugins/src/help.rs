//! Hover text for every parameter.
//!
//! Keyed on the parameter's own `name()` rather than passed in at the call site, so
//! `every_parameter_explains_itself` can walk `param_map()` and fail with the names it
//! cannot find. Passing the text in would make a parameter with no explanation compile
//! and draw normally.
//!
//! Ranges and units belong to the slider, not here.

/// The hover text for a parameter, by its display name.
///
/// Deliberately not a range or a unit: the slider shows both, and repeating them here
/// would only give two places to get them wrong.
pub fn help(name: &str) -> Option<&'static str> {
    Some(match name {
        // ---- Output ----
        "Channel Mode" => {
            "Whether the input is summed before it enters and how many channels leave. \
             Mono -> Stereo sums the input but still lets the network spread it, which \
             is the usual choice on a mono source."
        }
        "Mix" => "Dry against wet for the whole plugin, after both the delay and the reverb.",
        "Engine A Level" | "Engine B Level" => {
            "How much of this engine reaches the output. The two engines run in parallel and \
             neither hears the other, so these balance two patterns rather than feeding one \
             into the next."
        }
        "Output" => "Level at the very end, after Mix.",
        "Duck" => {
            "How far the wet steps back while the source is playing, so a long tail can \
             stay long without sitting on top of the next phrase. Zero is off, which is \
             why there is no separate switch. The reduction is however many decibels the \
             input is above Threshold, so the duck reaches this depth exactly when the \
             input is this far over it."
        }
        "Swell" => {
            "How much of the decay the source takes away while it plays, so the tail opens \
             out after the note instead of arriving at full length. It shares the \
             detector, Threshold and Release with Duck, because both ask the input the \
             same question — but ducking moves the level and leaves the tail alone, \
             while this moves the tail and leaves the level alone."
        }
        "Duck Thresh" => {
            "The input level at which ducking starts. It keys on the input rather than \
             the tail, so the wet opens again when the source stops instead of merely \
             decaying faster — and it still works on a send, at a mix of 100 %, where \
             there is no dry to be heard."
        }
        "Duck Release" => {
            "How fast the wet comes back once the source stops. The musical control of \
             the three: short and the reverb blooms between words, long and it stays \
             down across a phrase. There is no attack, because the room has to be \
             cleared by the transient that needs it."
        }

        "Ceiling" => {
            "A brickwall the output cannot pass, after everything including Output. It is \
             insurance rather than a sound: nothing else here bounds the level, and \
             feedback with Character, or Freeze, can push the wet well past unity. There \
             is no bypass because 0 dB is one — at that setting the only thing it catches \
             is a sample that would have clipped. The attack is instant and there is no \
             lookahead, so a sustained overload distorts rather than ducking smoothly."
        }

        // ---- Post tone, outside every feedback loop ----
        "Micropitch" => {
            "How far the two detuned taps sit either side of the original, in cents. The \
             pair are reciprocals rather than mirrors, so up and down are the same \
             musical distance. Does nothing while Micropitch Mix is at zero."
        }
        "Micropitch Mix" => {
            "How much of the detuned pair is heard. At zero the block is bypassed and \
             Micropitch has no effect at all."
        }
        // One entry each. The Reverb's pair and the delays' pair are the same two
        // controls under the same names: on the wet path only, outside every loop.
        "Wet High-pass" => {
            "Rolls the bass out of the wet signal, and only the wet signal. The dry path \
             never reaches it, so this thins the effect against the source rather than \
             thinning the track."
        }
        "Wet Low-pass" => {
            "Rolls the top off the wet signal. Outside every feedback loop, so unlike \
             Damping it takes the same amount off every repeat instead of a little more \
             on each lap, and moving it cannot change how long a tail lasts. The quickest \
             cure for digital hiss in a tail, because it sits after the stage that makes it."
        }

        // ---- Delay ----
        "Delay Range" => {
            "Which band the delay time sliders cover, from flanging to two seconds. \
             Changing it rescales the times rather than holding them, so a setting moves \
             with the range."
        }
        "Delay Time L" => {
            "Left delay time within the chosen Range. Ignored while Delay Sync is on, \
             which takes its time from Delay Div L instead."
        }
        "Delay Time R" => {
            "Right delay time within the chosen Range. Ignored while Delay Sync is on, \
             and overridden by Delay Link L/R."
        }
        "Delay Offset L" => {
            "Shifts the left time by a proportion of itself. A proportion rather than a \
             fixed number of milliseconds, so under sync it stays a fraction of the beat \
             instead of drifting against the tempo."
        }
        "Delay Offset R" => {
            "Shifts the right time by a proportion of itself. Under sync this is swing: \
             the right side lands off the grid by a fixed fraction of the beat."
        }
        "Delay Sync" => {
            "Takes the delay times from the host tempo and the Div controls instead of \
             the time sliders. Falls back to 120 bpm when the host reports no tempo, \
             which it may do with the transport stopped."
        }
        "Delay Div L" => "Left note division while Delay Sync is on.",
        "Delay Div R" => {
            "Right note division while Delay Sync is on. Overridden by Delay Link L/R."
        }
        "Delay Link L/R" => {
            "Makes the right side copy the left, whether the times are synced or free."
        }
        "Delay Feedback R" => {
            "Feedback for the right line alone. Separate from the left so two sides with \
             different times can still decay over the same span."
        }
        "Feedback Link R to L" => "Makes the right line's feedback follow the left's.",
        "Delay Feedback" => {
            "How much of each repeat returns to the input. The left line's value, and \
             both lines' while Feedback Link is on."
        }
        "Delay Input" => {
            "At zero the delay hears the dry signal as it is. At full, everything enters \
             the left line and nothing enters the right, giving cross-feed something to \
             bounce: that asymmetry is what makes a ping-pong. The left level holds \
             across the sweep, so turning it up does not change how loud the first \
             repeat is."
        }
        "Delay Cross-feed" => {
            "How much each line feeds the other rather than itself. With Delay Input up, \
             this is what makes the repeats alternate across the stereo field."
        }
        "Delay Cross-feed R" => {
            "How much the right line is written from the left, where Cross L is how much \
             the left is written from the right. The two need not agree: at full one way \
             and none the other, one side keeps its own repeats and the other only echoes \
             them, a lap behind. Turn Link Cross-feed off to reach it."
        }
        "Cross-feed Link R to L" => {
            "Holds the right cross-feed at the left's, which is the symmetric figure every \
             delay has: the sides either stay apart or swap. Off, the two are set \
             separately."
        }
        "Delay Offset" => {
            "A second read on the line, placed a fraction of the time past the first, so \
             each lap arrives twice. At zero there is one arrival a lap."
        }
        "Delay Div" => "The note division the time follows while Delay Sync is on.",
        "Mod Stereo" => {
            "How far apart the two lines read the sweep, in turns. At zero they swing \
             together, which moves the image rather than widening it; at half a turn one \
             rises while the other falls."
        }
        "Mod Bias" => {
            "Shifts the sweep off its resting time, in the same milliseconds the depth is \
             in. The sweep keeps its width and sits somewhere else, which on two lines \
             moves the ratio between them rather than both equally."
        }
        "Mod Jitter" => {
            "How much the sweep wanders off its own period. None is a machine and a little \
             is a mechanism with slack in it; this is what separates a tape from a chorus \
             set to the same depth and rate."
        }
        "Tap 1 Depth" | "Tap 2 Depth" | "Tap 3 Depth" | "Tap 4 Depth" => {
            "This tap's share of the sweep depth. One is the depth the line was given and \
             zero holds the tap still while the others move. Four taps at different depths \
             are four voices rather than four echoes, which is the layout a chorus wants."
        }
        "Tap 1 Phase" | "Tap 2 Phase" | "Tap 3 Phase" | "Tap 4 Phase" => {
            "Where this tap reads the shared sweep, in turns. The taps share one \
             oscillator, so spreading them around it is what makes them swing against each \
             other: thirds for three voices, quarters for four."
        }
        "Mod Skew" => {
            "How lopsided the sweep is. At zero it is the shape the Shape control names. \
             Turned either way the sweep rises faster than it falls, or the reverse, \
             which is what the analogue choruses worth copying actually do: the circuit \
             charging the sweep is not the circuit discharging it. The ends of the sweep \
             stay where they are, so this can be moved while a note is playing."
        }
        "Taps" => {
            "How many places the delay is heard from, counting the one it always had. \
             Each extra tap is read from the same line and never fed back, so adding \
             them cannot change the loop or its stability."
        }
        "Tap Spacing" => {
            "How far apart the taps sit, as a multiple of the delay time, and which side \
             of the first repeat they fill. Positive spreads them after it: a train of \
             echoes. Negative fills the time before it, so the delay time is the end of \
             the figure rather than its first step, and each lap repeats the figure \
             instead of averaging it into a wash. That is the circular delay sound."
        }
        "Tap Decay" => {
            "How far each tap falls below the one before it, which is what keeps a long \
             train in proportion. At zero every tap is as loud as the first."
        }
        "Tap Spread" => {
            "How much of the pattern's stereo image comes from the taps' own positions \
             rather than from where the input already sits. At zero a tap is heard where \
             its line is; at full the pattern makes the image."
        }

        // The Delay front end's tap grid: the same four facts about one tap, four times
        // over. Matched together rather than written out per tap, because the text is about
        // what the control *is* and that does not change with the number on it.
        "Tap 1 Spacing" | "Tap 2 Spacing" | "Tap 3 Spacing" | "Tap 4 Spacing" => {
            "Where this tap reads, as a multiple of the delay time added to the base read. \
             Zero is the tap the delay always had. Positive reads later, filling the time \
             after the first repeat: a train. Negative reads earlier on the same line, \
             which puts the delay time at the end of the figure rather than its first step \
             — so each lap repeats the pattern instead of averaging it into a wash. That is \
             the circular delay sound."
        }
        "Tap 1 Level" | "Tap 2 Level" | "Tap 3 Level" | "Tap 4 Level" => {
            "How loud this tap is heard. Independent of Send, because a tap can be trimmed \
             at the output and still feed the loop whole."
        }
        "Tap 1 Pan" | "Tap 2 Pan" | "Tap 3 Pan" | "Tap 4 Pan" => {
            "Where this tap sits once Tap Spread is up; at zero Spread it is not heard at \
             all. Two taps hard apart and a third in the centre is what makes a group of \
             arrivals read as coming round rather than marching away."
        }
        "Tap 1 Send" | "Tap 2 Send" | "Tap 3 Send" | "Tap 4 Send" => {
            "How much of this tap goes back into the loop as well as to the output. A share \
             of the feedback rather than an addition to it, so the loop's own length and \
             stability do not move however many taps send. It reaches a different sound \
             from the layout above: a train that multiplies rather than one that circulates."
        }
        "Tap 1 Cross Send" | "Tap 2 Cross Send" | "Tap 3 Cross Send" | "Tap 4 Cross Send" => {
            "How much of this tap goes into the other engine's loop instead of its own. \
             Weighed against this tap's own Send in the same budget, so raising one takes \
             from the other rather than adding: the pair cannot run away whatever the \
             eight knobs say. What it buys is each engine's pattern turning up in the \
             other's train."
        }
        "Delay Character" => {
            "How hard the delay is driven into its soft clipping, bit reduction and rate \
             reduction. What those are is set by Character Device."
        }
        "Character Device" => {
            "Which device Delay Character drives: Analog is a companded bucket brigade \
             that darkens with the delay time, Tape adds magnetic hysteresis and wow, \
             Digital is word length and sample rate, Tube is asymmetric drive that \
             blocks and recovers slowly, Solid State clips harder and recovers at once. \
             Each device only touches the blocks it actually had."
        }
        "Character In Loop" => {
            "Whether the character stage sits inside the feedback path, so each repeat is \
             degraded again, or after it, so the degrading happens once. In the loop is \
             what makes a tape delay fall apart as it repeats."
        }
        "Delay Damping" => {
            "Low-pass inside the delay's feedback path, so every repeat is darker than \
             the last. Scaled further by Character Device."
        }
        "Delay Diffusion" => {
            "Smears each repeat in time, so a clean echo becomes a soft one and then a \
             wash. It is in the feedback path, so the smearing accumulates: the first \
             repeat is sharp and the last is a cloud. The repeats stay where the Time \
             knob put them whatever this is set to."
        }
        "Delay -> Out" => "How loud the delay is in the output, independent of the reverb.",
        "Mute Delay" => {
            "Silences the delay in the output while leaving its level where it was. The \
             send is unaffected, so the reverb carries on being fed by repeats you can \
             no longer hear."
        }
        "Delay -> Reverb Send" => {
            "How much of the delay's output is fed into the reverb, so the repeats are \
             themselves reverberated. At zero the two run side by side."
        }
        "Input -> Delay" => {
            "How much of the input reaches the delay. At zero the delay is silent and \
             anything you hear from it is its tail running out."
        }
        "Input -> Reverb" => {
            "How much of the input reaches the reverb directly. Turn this down with the \
             send up and the reverb hears only the delay's repeats, which puts the two \
             in series rather than side by side."
        }
        "Input -> Trem" => {
            "How much of the input reaches the tremolo. At zero the tremolo is out of \
             the circuit however its own controls are set, which is how it is switched \
             off."
        }
        "In -> Out" => {
            "How much dry signal reaches the output, before Mix blends it against the wet. \
             Two controls over one path: at Mix 100% the dry is gone whatever this says."
        }
        "Trem -> Out" => {
            "How loud the tremolo is in the output on its own, before anything it feeds. \
             Up on its own it is a tremolo pedal; at zero with a send up, only what it \
             pushes into the delay or the reverb is heard, and the signal you hear \
             underneath stays steady."
        }
        "Trem -> Delay" => {
            "How much of the tremolo's output the delay is fed. Where the delay time \
             falls against the tremolo's cycle decides whether the repeats deepen the \
             pulse or fill its troughs, so this is a tuning worth hunting for rather \
             than a level to set once."
        }
        "Trem -> Reverb" => {
            "How much of the tremolo's output the reverb is fed. A tail fed a pulsing \
             signal pumps at its input rather than in the tail, which is a different \
             sound from modulating the tail itself."
        }
        "Mod Depth" => {
            "How far the delay times wander. A little stops a clean repeat sounding \
             static; a lot is chorus or vibrato."
        }
        "Mod Rate" => "How fast the delay times wander.",
        "Mod Shape" => "The waveform the delay modulation follows.",
        "Mod Stereo Phase" => {
            "How far apart the two sides' modulation sits. At zero both wander together, \
             which is vibrato; wide apart it opens into stereo movement."
        }

        // ---- Input modulation ----
        "Tremolo" => {
            "Where the tremolo sits, and as with the gate the two places are different \
             devices. Input puts it in front of everything, so the dry you hear under the \
             effects pulses with them — a tremolo pedal. Into Effects pulses only what \
             the delay and the network are fed, leaving the dry steady underneath. At \
             full wet the two are the same thing."
        }
        "Trem Rate" => "How fast the level pulses.",
        "Trem Sync" => {
            "Take the rate from the host's tempo instead of the Rate knob. The knob then \
             shows the division driving it."
        }
        "Trem Div" => {
            "Which note length one pulse lasts, when Sync is on. A division faster than \
             the Rate knob can reach lands on its top end."
        }
        "Trem Depth" => {
            "How far the level falls at the bottom of each pulse. At full depth it \
             reaches silence, which is a gate with a sine on it rather than a louder \
             tremolo."
        }
        "Trem Shape" => {
            "The waveform the level follows, as an axis rather than a list: triangle at \
             one end, square at the other, sine in the middle. The square is steep rather \
             than instant, because a true one would click."
        }
        "Trem Phase" => {
            "How far apart the two sides pulse. At zero both duck together, which is a \
             tremolo; half a turn puts them in opposition, which is an auto-pan."
        }
        "Trem Stereo" => {
            "How far apart the two sides pulse. At zero both duck together, which is a \
             tremolo; half a turn puts them in opposition, which is an auto-pan."
        }
        "Trem Skew" => {
            "How much of the cycle is spent falling rather than rising. Negative falls \
             sharply and recovers slowly, which is what an optical cell does; positive is \
             the other way round. The centre is the shape as it was."
        }
        "Trem Bias" => {
            "Which end of the cycle the level loiters at. Positive sits open and dips; \
             negative sits shut and pulses. It moves the baseline without widening the \
             swing, so the end it leans away from stops quite reaching."
        }
        "Trem Jitter" => {
            "How much of the movement is drift rather than oscillator. A little is a lamp \
             on an unsteady supply; all the way is no cycle left at all."
        }
        "Trem Bands" => {
            "How far apart the low and high halves of the signal pulse. At zero they move \
             together, which is a tremolo; half a turn puts them in opposition, which is \
             a harmonic tremolo — the tone sweeps and the level stays where it is."
        }
        "Trem Split" => {
            "Where the signal divides into the two halves Bands moves against each other. \
             Does nothing while Bands is at zero, because then there is only one half."
        }
        "Trem Medium" => {
            "Which machine the signal is pretending to have come through. Clean is no \
             machine at all. The oscillator is in front of it, so the loud half of each \
             cycle is driven harder than the quiet half."
        }
        "Trem Character" => {
            "How far into the medium the signal is pushed. Nothing to drive on Clean."
        }

        // ---- Reverb ----
        "Pre-delay" => {
            "Silence between the dry sound and the start of the tail. Reads as distance \
             from the wall rather than as a delay."
        }
        "Density" => {
            "One control from a single clean delay to a diffuse cloud, moving line count, \
             scattering, diffusion, stereo spread and modulation together. The ends are \
             meant to be different things, not more or less of one thing."
        }
        "Lines (Max)" => {
            "A CPU ceiling, not a sound control: Density still makes its whole journey \
             within whatever ceiling is set here."
        }
        "Mix Topology" => {
            "How the lines feed each other. Scatter sends every line to every other; \
             Rings pass signal around closed groups, which is what Input Focus turns \
             into a circulating delay."
        }
        "Input Focus" => {
            "Where the input enters the network: at zero it is spread over every line, at \
             full it enters one line per ring. Pairs with Mix Topology — on a ring, turn \
             it up for a circulating delay whose taps land at the cumulative line delays."
        }
        "Decay (T60)" => {
            "How long the tail takes to fall by 60 dB. Held roughly constant as Size \
             changes, so the two can be set independently."
        }
        "Size" => {
            "How far apart the delay lines are, which is the space's dimensions. Decay is \
             compensated as this moves, so a bigger room does not also become a longer one."
        }
        "Tone" => {
            "One control from dark to bright, moving the in-loop damping and the bass \
             multiply together. Kept clear of the band where damping provokes throb."
        }
        "Reverb Mod Depth" => {
            "How far the reverb's delay lines wander. The cure for a tail that is \
             spectrally smooth but still heard as ringing."
        }
        "Reverb Mod Rate" => "How fast the reverb's delay lines wander.",
        "Matrix Mod Depth" => {
            "Rotates the mixing matrix itself rather than the delay lengths, so the lines \
             exchange energy in a slowly changing pattern. The matrix stays orthogonal \
             throughout, which is what keeps this safe at any depth."
        }
        "Matrix Mod Rate" => "How fast the mixing matrix rotates.",
        "Spread Mod Depth" => {
            "Sweeps where the input enters the network, from spread over every line \
             toward one line per ring and back. Held still, that setting is close to a \
             level trade; swept, it is movement the static control never reaches."
        }
        "Spread Mod Rate" => "How fast the injection point sweeps.",
        "Reverb Mod Shape" => {
            "The waveform of the reverb's own sweep, from a sine through to a triangle. \
             Safe at any setting: this moves read positions and never the mixing matrix."
        }
        "Reverb Mod Skew" => {
            "Makes the reverb's sweep rise and fall at different rates, which no entry in \
             a waveform table does."
        }
        "Reverb Mod Bias" => {
            "Pushes the reverb's sweep to one side of its travel, so the lines spend more \
             of each cycle long than short, or the other way about."
        }
        "Reverb Mod Jitter" => {
            "Wanders the rate of the reverb's sweep. Enough of it turns a periodic \
             wobble into a drift with no beat to lock onto."
        }
        "Ring Amount" => {
            "How many groups the lines are divided into under the Rings topology. Reduced \
             silently to a count that divides the line count evenly."
        }
        "Ring Separation" => {
            "How far apart the rings' delay times sit, so the groups are heard as \
             distinct spaces rather than one."
        }
        "Width" => "How far apart the two output channels are placed.",
        "Freeze" => {
            "Holds the tail indefinitely and stops new input entering it. Safe to leave \
             on because the mixing matrix is orthogonal, so the held energy neither grows \
             nor dies."
        }
        "Reverb -> Out" => "How loud the reverb is in the output, independent of the delay.",
        "Mute Reverb" => {
            "Silences the reverb in the output while leaving its level where it was. The \
             tail carries on decaying underneath, so unmuting rejoins it part-way rather \
             than restarting it."
        }

        // ---- Gate / expander ----
        "Gate" => {
            "Where the gate sits, and the two places are different devices. Wet Output \
             cuts the tail off when the source stops, which is the gated-reverb sound. \
             Into Effects gates what the delay and the network are fed, so quiet playing \
             never earns a tail. The dry signal you hear underneath is untouched either \
             way."
        }
        "Gate Threshold" => {
            "The level the key signal has to reach to open the gate. It closes three \
             decibels lower: without that margin a signal sitting right at the threshold \
             chatters open and shut at the rate of its own ripple."
        }
        "Gate Range" => {
            "How far down closed is. A floor rather than a target, and rarely wanted at \
             its maximum — a tail cut to 40 dB down reads as a gate, while one cut to \
             silence reads as a fault."
        }
        "Gate Ratio" => {
            "How steeply the level falls away below the threshold. At 1:1 the gate is \
             bypassed entirely; by 20:1 it is indistinguishable from a hard gate, and the \
             middle is a downward expander that thins quiet passages rather than removing \
             them."
        }
        "Gate Attack" => {
            "How quickly the gain opens. Fast enough to catch a transient but not \
             instant: a step in gain is a step in the signal, which is a click."
        }
        "Gate Hold" => {
            "The shortest time the gate will stay open once the signal has dropped. The \
             control for material that dips in the middle of a note rather than at the \
             end of one, where hysteresis alone is not enough."
        }
        "Gate Release" => {
            "How quickly the gain closes once the hold has run out. Long release is a \
             tail that fades; short is the abrupt cut-off."
        }

        // ---- Shared by every front end that has one ----
        "Out Gain" => {
            "Level at the very end of this plugin, after everything else. Not touched by \
             a preset: a preset is a sound, and the level is set for the track."
        }

        // ---- Modulation: the swept delay chorus, vibrato and flanger ----
        "Delay Time" => {
            "How far back the swept copies are read from, with the sweep at rest. This \
             is the control that decides which of the three effects you are hearing: a \
             millisecond or two combs and flanges, ten to twenty-five is a chorus, and \
             past that it stops fusing and becomes a doubler."
        }
        "Sweep Sync" => {
            "Take the rate from the host's tempo instead of the Rate knob. The knob then \
             shows the division driving it."
        }
        "Sweep Div" => {
            "Which note length one sweep lasts, when Sync is on. A division faster than \
             the Rate knob can reach lands on its top end."
        }
        "Sweep Rate" => {
            "How fast the sweep runs. Slow is width and movement; fast enough and the \
             sidebands separate and it is heard as vibrato or as a warble rather than \
             as motion."
        }
        "Sweep Shape" => {
            "A continuous axis rather than a menu, with triangle at one end, sine in the \
             middle and square at the other. The places between the three are the point \
             of it: a sweep part-way to square spends longer at each extreme without \
             the jump. Square is a tanh-limited sine, so the edge is steep but finite."
        }
        "Sweep Skew" => {
            "Leans the sweep so the climb and the fall take unequal time, without \
             putting a corner in it. The up-down asymmetry old analogue units have, \
             which is a bigger part of their character than the waveform is."
        }
        "Sweep Bias" => {
            "Shifts where the sweep sits without widening how far it reaches, so a depth \
             chosen to keep the read pointer clear of the floor still clears it. Pushes \
             the time the sweep spends toward one end of its travel rather than the \
             other."
        }
        "Sweep Jitter" => {
            "Mixes filtered noise into the sweep. A blend rather than an addition, so it \
             takes the oscillator's place rather than widening the excursion: at full it \
             is the oscillator gone and the delay wandering on its own."
        }
        "Sweep Feedback" => {
            "Returns the swept output to its own input, which is what turns a chorus \
             into a flanger: the comb's peaks stop being gentle and start to ring. One \
             loop, fed by one read, which sweeps at the deepest voice's depth. Stops \
             short of unity because the loop has to stay stable."
        }
        "Sweep Flavour" => {
            "Which kind of machine the sweep pretends to be, and it decides more than \
             the tone. BBD means a bucket brigade, and a bucket brigade has a clock \
             rather than a read pointer, so its sweep reaches further out than in. That \
             asymmetry is part of what a bucket brigade is, which is why it is not a \
             separate control. Clean is no machine at all. The colour lands on what you \
             hear and not only on the repeats, so it is audible with the feedback at \
             zero, which is where a chorus lives."
        }
        "Sweep Character" => {
            "How much of the flavour is applied. Nothing at zero, and nothing at any \
             setting when the flavour is Clean, which is why it greys out there."
        }
        "Dry Level" => {
            "The untouched signal, as a channel of its own rather than one end of a \
             crossfade. That is what lets the dry and the voices be placed \
             independently. At zero there is nothing left for the voices to beat \
             against, which is vibrato; against one voice at about the same level the \
             comb is deepest, which is what a flanger wants."
        }
        "Dry Balance" => {
            "Where the dry sits. A balance and not a pan: the dry may be a stereo source \
             and summing it in order to place it would throw away the image the voices \
             are there to widen. The voices sum their input because each is one read of \
             one line and has nowhere else to come from."
        }
        "Voice 1 Level" | "Voice 2 Level" | "Voice 3 Level" | "Voice 4 Level" => {
            "How loud this voice is, and whether it is here at all: zero is off. There \
             is no count to set, because a level of zero already says it."
        }
        "Voice 1 Pan" | "Voice 2 Pan" | "Voice 3 Pan" | "Voice 4 Pan" => {
            "Where this voice sits. Every voice goes where its own pan puts it on both \
             channels, which is what lets a mono source hear voices spread across the \
             field — and why the input is summed on the way into them."
        }
        "Voice 1 Depth" | "Voice 2 Depth" | "Voice 3 Depth" | "Voice 4 Depth" => {
            "How far this voice sweeps, as a share of Delay Time rather than a figure in \
             milliseconds. That is deliberate: a sweep deeper than the time it is \
             centred on would ask for a read position that does not exist, and a share \
             cannot. Depth per voice and not level: the units these come from gave each \
             voice its own excursion and never a mixer for them, and voices at unequal \
             depths is what keeps three of them from sounding like one loud one."
        }
        "Voice 1 Phase" | "Voice 2 Phase" | "Voice 3 Phase" | "Voice 4 Phase" => {
            "Where in the cycle this voice starts. Two voices half a turn apart are in \
             full opposition, which is where a stereo chorus gets its width: the voices \
             disagree about when, and the ear reads that as space. Three a third of a \
             turn apart is a tri-chorus."
        }
        "Wet Low Cut" => {
            "A high-pass on the voices alone, before the dry is added. The control a \
             chorus on a bass wants: dry and swept copy beat hardest at the bottom, \
             where the ear reads the beating as the level moving rather than as the \
             pitch. Off at its lowest setting."
        }
        "Wet High Cut" => {
            "A low-pass on the voices alone. Distinct from what Flavour does, which \
             darkens by modelling a medium: this darkens uniformly. On the wet rather \
             than the output, so it shapes the effect and leaves the dry as it arrived. \
             Off at its highest setting."
        }

        // ---- Phaser: the allpass cascade ----
        "Notches" => {
            "How many nulls the cascade makes. Notches and not stages, because a null \
             needs two allpass sections — each is a quarter turn at its own break \
             frequency — so an odd stage count has nowhere to put the leftover."
        }
        "Notch Centre" => {
            "Where the nulls sit when the sweep is at rest. The cascade's nulls fall \
             where its phase passes an odd half turn, which is arctan in frequency: they \
             are not evenly spaced, and no delay produces the ratios they land on."
        }
        "Notch Span" => {
            "How far the sweep carries the nulls, in octaves rather than hertz. The \
             sweep is geometric, so a span that is right down low is inaudible up high \
             if it is written as a frequency."
        }
        "Notch Rate" => "How fast the nulls sweep.",
        "Notch Sync" => {
            "Take the rate from the host's tempo instead of the Rate knob. The knob then \
             shows the division driving it."
        }
        "Notch Div" => {
            "Which note length one sweep lasts, when Sync is on. A division faster than \
             the Rate knob can reach lands on its top end."
        }
        "Notch Shape" => "The waveform the nulls are swept with.",
        "Notch Skew" => {
            "Leans the sweep so the climb and the fall take unequal time, without \
             putting a corner in it."
        }
        "Notch Feedback" => {
            "Returns the cascade's output to its own input, which sharpens the nulls and \
             raises resonant peaks between them. The difference between a phaser you \
             notice and one you do not."
        }
        "Notch Depth" => {
            "How much of the cascade is summed against the dry. A sum rather than a \
             crossfade, because the notches *are* the interference between the two: at \
             full wet an allpass cascade passes everything and there are no notches at \
             all. Zero is the input untouched."
        }
        "Notch Phase" => {
            "How far apart in the cycle the two sides sweep. Half a turn is full \
             opposition: one side's notches are climbing while the other's fall."
        }

        // ---- Micropitch and Tremolo, in their own plugins ----
        "Detune Depth" => {
            "How far the detune wanders either side of where the Detune knobs set it. A \
             fixed detune makes a fixed comb against the dry and the ear finds it and \
             holds on; a cent or so of drift keeps the nulls moving. The two sides travel \
             in opposition, each in its own direction, so a pair at +8 and -8 runs +7..+9 \
             and -7..-9 and is never one voice twice."
        }
        "Detune Rate" => {
            "How fast the drift travels. Slow is the setting: a wander over several \
             seconds reads as two players, and the same depth at a few hertz is vibrato, \
             which is a different effect."
        }
        "Detune Shape" => {
            "The drift's waveform, from triangle at zero to square at one. A triangle \
             passes through every detune between the two ends; a square spends its time \
             at the ends and steps between them."
        }
        "Detune Jitter" => {
            "How unsteady the drift is. At zero it is a clean cycle, which is still a \
             pattern the ear can learn; turning it up makes the wander arrive late and \
             early and never twice at the same place, which is what a second player does \
             and an oscillator does not."
        }
        "Detune Skew" => {
            "How far the drift's rise and fall are from equal. At zero it takes as long \
             to widen as to narrow; away from zero one of the two is quick and the other \
             is the rest of the cycle."
        }
        "V1 Cents" | "V2 Cents" => {
            "How far this side is detuned, and which way: up above zero and down below. \
             Opposite signs make a widener; the same sign on both sides moves the whole \
             part. Small is width without an audible pitch change, and past a few tens \
             of cents it stops reading as space and starts reading as out of tune."
        }
        "V1 Delay" | "V2 Delay" => {
            "How far behind this side starts, before its detune. A few milliseconds is a \
             delay's flavour and pushes the two sides apart; a few hundred is a second \
             take rather than a thicker one, and the detune is what keeps the two from \
             phasing against each other."
        }
        "V1 Level" | "V2 Level" => {
            "How much of this voice reaches the Mix. Separate from Mix itself, which is \
             the blend both voices share: turning one of these to zero leaves a single \
             detuned voice against the dry signal, which is a setting in its own right."
        }
        "V1 Pan" | "V2 Pan" => {
            "Where this voice sits, from hard left to hard right. The two start hard \
             apart, which is the widener; bringing both to the centre is a detune that \
             is still a detune after the sides are summed, for a mono part."
        }
        // ---- Spring, in its own plugin ----
        "Tank Size" => {
            "How long the springs are, all three together. A bigger tank takes longer to \
             answer and spreads each splash further; a small one is stiff and quick. It \
             is the one physical property of a tank worth reaching, which is why it is \
             the only control here that is about the tank itself."
        }
        "Tank Drive" => {
            "How hard the two amplifier stages either side of the tank are run. The first \
             drives the input transducer and the second reads the pickup; at zero both \
             are a wire. Up, the tank clanks the way a real one does when the amplifier \
             in front of it is working."
        }
        "Emphasis" => {
            "Lifts the top before the tank and puts it back after. Two things at once: it \
             buries the tank's own hiss under the matching cut on the way out, and \
             because the lift lands before the driver, a bright transient hits the \
             distortion harder than its level alone would suggest. It is how sharply the \
             tank cracks."
        }
        "Spring Mix" => "Dry against the tank, for the whole plugin.",

        "Threshold" => "Where compression starts. Everything the flutter does happens above this.",
        "Ratio" => "How hard it pulls back above the threshold. 1 is off; by 20 it is a limiter.",
        "Knee" => "How gradually the ratio arrives, spread either side of the threshold.",
        "Attack" => "How fast it clamps down on something that crosses the threshold.",
        "Release" => "How fast it lets go again. This is the time Release Flutter walks.",
        "Makeup" => "Level put back after the compression, before the mix.",
        "Flutter Sweep" => {
            "How far the oscillator walks the threshold, which is what makes the tremolo. \
             It only moves what the compressor is already moving, so quiet passages stay still."
        }
        "Release Flutter" => {
            "How far the oscillator walks the release time. Measures as almost nothing: \
             release sets how fast the gain recovers, not where to. Reach for Sweep instead."
        }
        "Flutter Rate" => "How fast the oscillator runs, for both destinations.",
        "Flutter Shape" => "Sine through triangle to ramp, as one axis.",
        "Flutter Skew" => "Leans the waveform, so the rise and the fall take different times.",
        "Flutter Bias" => "Pushes the sweep off centre, toward one end of its travel.",
        "Flutter Jitter" => {
            "Randomises each cycle, so the flutter stops being something you can tap along to."
        }

        "Trem Mix" => "Dry against the modulated signal for the whole plugin.",

        // ---- Ring, in its own plugin ----
        "Ring Carrier" => {
            "How fast the carrier runs, from a slow sway at the bottom to a clangorous \
             hard tone at the top. It is the control that decides which of the three \
             effects this is: below hearing the gain is heard as the level moving, and \
             above it the two sidebands part company with the source and are heard as \
             notes of their own. The readout under Depth names where you are."
        }
        "Ring Sync" => {
            "Takes the carrier from the host's tempo instead of the knob. The fastest \
             division a host offers is near the bottom of the carrier's range, so this \
             reaches the slow, rhythmic end and not the clangorous one — which is the \
             end that wants to be in time anyway."
        }
        "Ring Div" => {
            "Which division the carrier runs at while Sync is on. The knob is put away \
             while it is, because the two would otherwise be two answers to one question."
        }
        "Ring Depth" => {
            "Where the carrier sits against the dry signal, which is the whole axis this \
             plugin is built on. At zero it is a wire. Below halfway the carrier never \
             reaches zero, so the gain is an envelope and the source is still in the \
             output with sidebands around it. At halfway it just touches zero, and past \
             that it crosses — the signal turns over for part of every cycle and the \
             source itself drops out, until at full there is none of it left and only \
             the sum and difference remain. There is no Mix knob because this is it: \
             blending the dry back in is the same arithmetic as turning this down."
        }
        "Ring Stereo" => {
            "How far the right channel's carrier lags the left. At audio rate this reads \
             as width rather than as movement across the field: the two sides get the \
             same sidebands with different phases, which is what pulls them apart. At \
             the top of the range the two carriers are in opposition and a mono sum \
             cancels the effect outright, so check a wide setting in mono before \
             committing to it."
        }
        "Ring Shape" => {
            "The carrier's waveform, from triangle through sine to square. A sine puts \
             energy at the sum and the difference and nowhere else, which is two new \
             partials for every one that went in; anything else gives the carrier \
             harmonics of its own and each of those brings a pair with it, so the result \
             is a cluster. It is also the control that decides whether the top of the \
             carrier's range folds, and a sine never does."
        }
        "Ring Skew" => {
            "How far the carrier's rise and fall are from equal. At zero they match. \
             Away from it the cycle leans, which puts energy into even harmonics of the \
             carrier and so into a second family of sidebands between the first."
        }
        "Ring Bias" => {
            "Which end of its cycle the carrier loiters at, with both of its peaks pinned \
             where they were. Not another Depth: Depth decides how much of the source \
             survives, and this leaves that alone and changes the balance between the \
             sidebands instead."
        }
        "Ring Jitter" => {
            "How unsteady the carrier is. The wander is far slower than the carrier runs \
             whatever it is set to, so this is not a detune — it is an oscillator whose \
             amplitude collapses and recovers at random, which is a supply that cannot \
             hold it."
        }

        _ => return None,
    })
}
