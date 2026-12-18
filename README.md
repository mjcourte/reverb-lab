# reverb-lab

Reverb, delay, and modulation (etc.) plugins for VST3 and CLAP, written in Rust. Thats right, not C++/JUCE. Good idea? No. But here we are. I don't know what this will become, but for now its a bunch of educational (to me) reverb math, in the shape of VSTs.

**Download:** Windows builds are on the [releases page](https://github.com/mjcourte/reverb-lab/releases).

- You will find a very shallow treatment of medium colouration modes in `dsp-core/src/controls/character` (eg. tape, BBDs, etc.). This is not a whitebox modelling project. Its just not that serious. It just needs to "do the thing".
- If you are ethically adverse to the use of AI in all things, just know that as a working developer I'm telling you AI is in all code now, including this.
- BitShop? Well its an inside joke because I have a wood workshop... and these bits have taken me away from it.

## Recommended reading

- [Julius O. Smith III's "Physical Audio Signal Processing"](https://www.dsprelated.com/freebooks/pasp/), the source of almost all of the math implemented here.
- [Steven W. Smith's "The Scientist and Engineer's Guide to Digital Signal Processing"](https://www.dspguide.com/), the one that got me through grad school.
- Sean Costello's (aka Valhalla DSP) [blog](https://valhalladsp.com/blog/)
- The [Relab Learning Center](https://relabdevelopment.com/lc-article-taxonomy/lx480-dual-engine-reverb/) for some insights on Lexicon algorithms.
- Forum discussions of your favorite oldschool digital rack gear's classic presets.
- Any kind of education that involves math, signal processing, programming, and system design. You need to get a feel for it yourself before you dive in with LLMs.

## If you are here because you want to (quickly and or vibe) write a plugin, use JUCE instead

- [JUCE](https://github.com/juce-framework/JUCE) is a mature C++ framework with a complete GUI toolkit and one codebase that wraps VST3, AU, AUv3, AAX and LV2, and it is dual AGPLv3 and commercial.
- This repository deliberately starts from scratch. `dsp-core` has no dependencies at all, because I wanted to get into the DSP code myself.
- The VST format shell is [nice-plug](https://crates.io/crates/nice-plug). The ecosystem here is much smaller than JUCE.
- The plugin UIs are written here using [rust_egui](https://www.egui.rs/) with some custom widgets and gestures. I'd charitably call it a "sliding-tile traffic jam". Lets call this _foreshadowing_.
- Measurement of DSP outputs is DIY here, for testing and tuning purposes. Old habits die hard.
- CPU performance benchmarking is done via [Criterion](https://github.com/bheisler/criterion.rs).

## Known issues

Questions, bugs and requests go in [GitHub issues](https://github.com/mjcourte/reverb-lab/issues).

- **Text entry into a panel is unreliable in some hosts.** The host owns keyboard focus and sees no native text field where egui draws its own widgets, so a value you try to type may never arrive. Upstream and open: [nih-plug 219](https://github.com/robbert-vdh/nih-plug/issues/219), with [nih-plug 105](https://github.com/robbert-vdh/nih-plug/issues/105) for the `TextEdit` case. Knobs, drags and the mouse wheel are unaffected.
- **On Windows keystrokes do not reach the host when plugin UI is in focus.** Aka using spacebar to start and stop playback. The editor surrenders focus and answers that it does not want the key, and baseview's Windows backend reads the message, discards that answer and blanks it. MacOS works as intended. Filed as [issue 77](https://github.com/mjcourte/reverb-lab/issues/77), with the trace in [`editor/DEAD-ENDS.md`](crates/dsp-plugins/src/editor/DEAD-ENDS.md).

## ~Customer~ Support

- This is a free repo.
- For serious problems please make an issue with enough detail to follow up. Do your best to investigate on your end first.
- If I find its not a code issue, I will close as wontfix. Mercilessly.
