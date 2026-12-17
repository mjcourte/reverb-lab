# Architecture decision records

One file per decision, numbered, written once and then amended only by a later record
that supersedes it. The point is that **a decision's reasoning outlives the code that
embodies it**: when a module is rewritten, the rejected alternatives and the measurements
that ruled them out are exactly what the next person needs and exactly what a diff
destroys.

This archive exists because `dsp-core`'s design rules cap what a comment may carry —
what the code cannot say, and no more. That rule only works if the trimmed reasoning has
somewhere to go. It goes here, and the comment points at the number.

## Format

```
# ADR-NNNN: <decision, as a statement>

Status, Date, Supersedes / Superseded by
## Context      — what forced a choice
## Decision     — what was chosen
## Alternatives — what was rejected, and the evidence
## Consequences — what this costs, including what it rules out
## Evidence     — the bin, test or measurement that holds it up
```

Measured figures belong in `dsp-measure` and the README, which regenerate them. An ADR
quotes a figure only where the code that produced it is gone, and says so.

## Index

A title should say the decision without needing the project's vocabulary first.

| # | Decision | Status |
|---|---|---|
| [0001](0001-never-expose-the-feedback-matrix.md) | Expose the input and output vectors, never the feedback matrix | Accepted |
| [0002](0002-generate-a-dense-feedback-matrix.md) | Generate a dense feedback matrix from two parameters | Accepted |
| [0003](0003-interpolate-the-mixer-along-a-geodesic.md) | Interpolate the mixing matrix along a geodesic, using a matrix exponential | Accepted |
| [0004](0004-negacyclic-shift-makes-rings-continuous.md) | Make ring routing a continuous control, using a negacyclic shift | Accepted |
| [0005](0005-one-density-control-staged-not-parallel.md) | Drive six structural settings from one density control, staged not parallel | Accepted |
| [0006](0006-keep-in-loop-damping-above-7-khz.md) | Keep in-loop damping above 7 kHz so the tail does not throb | Accepted |
| [0007](0007-place-character-blocks-in-the-loop.md) | Place the character blocks inside the feedback loop | Accepted |
| [0008](0008-detune-instead-of-pitch-shifting.md) | Offer a few cents of detune instead of a pitch shifter | Accepted |
| [0009](0009-dispatch-the-matvec-to-const-generic-code.md) | Dispatch the mixer's matrix-vector product to const-generic code | Accepted |
| [0010](0010-defer-simd-across-delay-lines.md) | Defer SIMD across delay lines until its cost is justified | Deferred |
| [0011](0011-comments-carry-what-code-cannot.md) | Comments carry only what the code cannot | Accepted |
| [0012](0012-measure-with-more-than-one-method.md) | Treat a single measurement method as a hypothesis, not a result | Accepted |
| [0013](0013-four-diffusers-per-line.md) | Four allpasses per delay line, not two | Accepted |
| [0014](0014-decimation-needs-reconstruction.md) | Decimation needs a reconstruction filter, not only anti-aliasing | Accepted |
| [0015](0015-line-counts-are-powers-of-two.md) | Line counts are powers of two | Accepted |
| [0016](0016-modulate-the-matrix-not-the-delays.md) | Modulate the mixing matrix for movement without pitch movement | Accepted |
| [0017](0017-freeze-bypasses-the-losses.md) | Freeze bypasses the loop's losses and rounds the read positions | Accepted |
| [0018](0018-let-tests-own-their-tables.md) | Let a test own the table it checks | Accepted |
| [0019](0019-one-ratio-knob-for-gate-and-expander.md) | One ratio knob for gate and expander, in either of two positions | Accepted |
| [0020](0020-a-ping-pong-needs-three-things.md) | A ping-pong needs three things at once | Accepted |
| [0021](0021-depend-on-published-crates.md) | Depend on published crates, not a git branch | Accepted |
| [0022](0022-character-is-a-flavour-and-an-amount.md) | Character is a flavour and an amount, not one axis | Accepted |
| [0023](0023-quote-decay-per-band.md) | Quote decay per octave band, never broadband | Accepted |
| [0024](0024-the-brightness-axis-is-what-you-hear.md) | The region space's third axis is effective brightness, not in-loop damping | Accepted |
| [0025](0025-name-the-instruction-set-in-the-artifact.md) | Build for an explicit instruction set, and name it in the artifact | Accepted |
| [0026](0026-the-angle-that-mixes-best-depends-on-the-line-count.md) | The rotation angle that mixes best depends on the line count | Accepted |
| [0027](0027-asynchronous-modulation-rates-change-nothing-measurable.md) | Asynchronous per-line modulation rates change nothing measurable | Accepted |
| [0028](0028-the-continuum-is-one-matrix-parameter.md) | Delay and reverb are one structure, separated by density | Accepted |
| [0029](0029-what-is-allowed-to-be-a-mode.md) | What is allowed to be a mode | Accepted |
| [0030](0030-the-control-surface-has-three-tiers.md) | The control surface has three tiers, and promotion is a trim | Accepted |
| [0031](0031-sixteen-lines-is-the-ceiling.md) | Sixteen lines is the ceiling, and density comes from diffusion | Accepted |
| [0032](0032-the-background-artwork-fixes-the-editor-size.md) | The background artwork fixes the editor's size, and the layout is checked against it | Superseded by [0052](0052-the-background-is-generated-so-the-layout-decides-the-size.md) |
| [0033](0033-three-input-feeds-and-why-there-is-no-fourth.md) | Three feeds decide the routing, and the fourth one is refused | Accepted |
| [0034](0034-the-knob-is-written-here-and-the-wheel-turns-it-without-a-click.md) | The knob is written here, and the wheel turns it without a click | Accepted |
| [0035](0035-every-continuous-control-is-a-knob.md) | Every continuous control is a knob, and the panel shows only what is live | Accepted |
| [0036](0036-the-output-limiter-guarantees-a-ceiling-rather-than-sounding-good.md) | The output limiter guarantees a ceiling rather than sounding good | Accepted |
| [0037](0037-ducking-keys-on-the-input-and-has-no-attack-control.md) | Ducking keys on the input and has no attack control | Accepted |
| [0038](0038-swell-is-the-same-detector-as-ducking-with-a-second-destination.md) | Swell is the same detector as ducking, with a second destination | Accepted |
| [0039](0039-a-tap-is-heard-and-never-recirculated.md) | A tap is heard and never recirculated | Accepted |
| [0040](0040-the-bass-shelf-stays-first-order.md) | The bass shelf stays first order | Accepted |
| [0041](0041-diffuser-delays-are-fractional-and-interpolated-cubically.md) | Diffuser delays are fractional and interpolated cubically | Accepted |
| [0042](0042-the-decay-gain-calibrates-the-mean-of-the-loops-rates.md) | The decay gain calibrates the mean of a loop's decay rates, not the one you measure | Accepted |
| [0043](0043-a-tap-may-be-given-a-share-of-the-feedback-bus.md) | A tap may be given a share of the feedback bus, and the shares cannot exceed it | Accepted |
| [0044](0044-the-chain-lives-with-the-components-not-with-the-plugin.md) | The chain lives with the components, not with the plugin | Accepted |
| [0045](0045-a-preset-describes-the-instrument-not-the-controls.md) | A preset describes the instrument, not the controls | Accepted |
| [0046](0046-tap-spacing-is-signed.md) | Tap spacing is signed, and the negative half is where the loop is the figure | Accepted |
| [0047](0047-an-application-is-a-view-not-a-product.md) | An application is a view of one instrument, not a product of its own | Superseded by [0053](0053-the-plugin-becomes-a-suite-of-front-ends.md) |
| [0048](0048-a-preset-note-may-quote-what-the-preset-is-set-to.md) | A preset note may quote a figure, and only one the preset is set to | Accepted |
| [0049](0049-a-zero-gain-allpass-is-run-as-the-pure-delay-it-is.md) | A zero-gain allpass is run as the pure delay it is, and diffuser delays stop at two samples | Accepted |
| [0050](0050-density-is-rate-limited-in-the-plugin.md) | Density is rate-limited, on the plugin side, by rate and not by time | Accepted |
| [0051](0051-an-advanced-module-exposes-the-feedback-matrix.md) | An advanced module exposes the feedback matrix, normalised so it cannot diverge | Proposed |
| [0052](0052-the-background-is-generated-so-the-layout-decides-the-size.md) | The background is generated, so the layout decides the window's size | Accepted |
| [0053](0053-the-plugin-becomes-a-suite-of-front-ends.md) | The plugin becomes several plugins over one core, and a preset belongs to one of them | Accepted |
| [0054](0054-the-component-crate-is-named-for-what-it-is-and-its-folders-are-a-dependency-order.md) | The component crate is named for what it is, and its folders are a dependency order | Accepted |
| [0055](0055-the-plugin-crate-is-named-for-the-collection-it-is-and-the-bundle-for-the-product.md) | The plugin crate is named for the collection it is, and the bundle for the product | Accepted |
| [0056](0056-a-phaser-needs-a-second-kind-of-allpass.md) | A phaser needs a second kind of allpass, and the modulation plugin carries two structures | Accepted |
| [0057](0057-hysteresis-is-a-superposition-of-backlash-operators.md) | Tape hysteresis is a superposition of backlash operators, not a magnetic ODE | Accepted |
| [0058](0058-an-amplifier-is-a-device-on-the-character-axis.md) | An amplifier is a device on the character axis, not a second control | Accepted |
| [0059](0059-a-harmonic-tremolo-is-a-second-phase-offset.md) | A harmonic tremolo is a second phase offset, not a second effect | Accepted |
| [0060](0060-a-tank-is-bookended-by-one-block-in-two-placements.md) | A tank is bookended by one block in two placements, not by two stages | Accepted |
| [0061](0061-dispersion-is-its-own-structure-built-from-the-stretched-allpass.md) | Dispersion is its own structure, and the section it is built from is a stretched allpass | Accepted |
| [0062](0062-the-delay-is-a-chain-over-the-stereo-delay.md) | The Delay front end is a chain over the stereo delay, and its taps are a grid | Accepted |
| [0063](0063-a-dual-delay-and-a-multitap-are-two-plugins.md) | Two lines and a tap grid are two plugins, not two halves of one | Accepted |
| [0064](0064-cross-feed-is-a-pair-not-a-scalar.md) | Cross-feed is a pair, because the sides need not agree | Accepted |
| [0065](0065-the-cores-preset-list-is-the-networks-reverb-sounds.md) | The core's preset list is the network's reverb sounds, so a circulating delay left it | Accepted |
| [0066](0066-two-engines-is-the-only-honest-way-to-two-times.md) | Two tap engines, because widening one is what ADR-0063 closed | Accepted |
| [0067](0067-a-delays-diffusion-is-not-the-networks-turned-down.md) | A delay's diffusion is not the network's turned down, and a pre-echo is why | Accepted |
| [0068](0068-the-engine-split-is-over-times-and-a-level-is-a-switch.md) | The engine split is over times only, and a level is the switch a count was pretending to be | Accepted |
| [0069](0069-the-channel-menu-says-what-arrives-and-nothing-else.md) | The channel menu says what arrives, and nothing else | Accepted |
| [0070](0070-a-taps-send-is-a-vector-over-the-lines.md) | A tap's send is a vector over the lines, normalised in one budget | Accepted |
| [0071](0071-two-lines-are-one-when-their-writes-agree.md) | Two lines are one when their writes agree, not only when their settings do | Accepted |
| [0072](0072-a-detune-that-sits-still-is-a-comb.md) | A detune that sits still is a comb, so it drifts, and the pair drifts in opposition | Accepted |
| [0073](0073-ring-modulation-is-the-same-axis-as-tremolo-and-a-second-block.md) | Ring modulation is one control with tremolo, and a second block all the same | Accepted |
| [0074](0074-a-user-preset-is-plain-values-in-the-players-own-folder.md) | A user preset is plain values in the player's own folder, and carries the parameters the host cannot see | Accepted |
| [0075](0075-a-meter-is-not-a-parameter-and-its-ballistics-belong-to-the-audio-thread.md) | A meter is not a parameter, and its ballistics belong to the audio thread | Accepted |
