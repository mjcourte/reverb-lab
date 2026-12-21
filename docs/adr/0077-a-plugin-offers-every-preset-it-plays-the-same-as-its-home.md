# ADR-0077: A plugin offers every preset it plays the same as the plugin that owns it

**Status** Accepted · **Date** 2026-12-20 · **Amended** 2026-12-20 (the Mega into the Lab passes, after two changes it found; the delays into the Mega pass, after two more; see the Addenda) · **Supersedes** the clause of ADR-0053 that a preset is offered by one front end only. The rest of ADR-0053 stands, including that a preset belongs to one.

## Context

ADR-0053 made each preset belong to one front end, and its addendum made that structural: the core holds one list per engine-backed front end, and a preset is in one or the other. That rule did its job, which was to stop a tag read at the panel deciding ownership. Its side effect is that a sound one plugin can already make may only be found in another. The Lab plays everything the Reverb plays, and still sent a player to the Reverb for a hall.

## Decision

**A preset has one home and may be offered by more than one plugin.** It is written, measured and named in one core list, as before. A plugin that contains another also offers the presets of the one it contains, after its own and under a heading naming their home.

**It is offered only where the containing plugin plays it the same.** A test loads the preset into both real plugins through their own writers, plays one signal through both, and requires the outputs to agree to the bit. Where a hop is not exact, the test says so and the preset stays at home. Containment is a claim each hop has to pass, not something read off the plugins' names.

**A promoted preset closes what its home does not have.** A preset is complete, so the controls of the larger plugin that its home lacks have to be set. They are set to *out of circuit*, not to the larger plugin's defaults: every stage the home lacks is fed nothing and heard nowhere, and every modulator it lacks sits at no depth with its shape at defaults. Those are the two rules `no_preset_routes_signal_where_it_is_not_heard` and `no_preset_shapes_a_modulator_at_no_depth` already hold every preset to.

The first hop is Reverb into Lab. The rest of the chain in mjcourte/reverb-lab#143, the delays into the Mega and the Mega into the Lab, is a hypothesis for the same test.

## Alternatives

**Copy the preset into the larger plugin's list.** Two literals then describe one sound and drift apart, which is the failure ADR-0053 was written against.

**A tag on each preset naming every plugin that offers it.** That is a property of the plugins written onto the sound, the thing the addendum to ADR-0053 removed.

**Offer by containment alone, without a test.** The Reverb hides groups at fixed values, and a preset that wanted one of them changed would play differently in the Lab with nothing to say so.

## Consequences

A plugin's menu grows by every preset of every plugin it contains, so the menu has to say where each one lives. Names have to be unique across everything one menu offers, not only within one list. A preset's note is written for its home and may name a control the larger plugin labels differently. Promotion runs one way: a plugin never offers a preset from one that contains it.

## Evidence

`every_reverb_preset_plays_the_same_in_the_lab` and `every_mega_preset_plays_the_same_in_the_lab` in `dsp-plugins/src/front/lab/tests.rs`, which also require each preset to move the Lab off its opening sound, so that a load that wrote nothing cannot pass. `the_lab_offers_its_own_presets_then_the_reverbs_then_the_megas_menu` holds the order, the headings and the uniqueness of names.

## Addendum, 2026-12-20: the Mega into the Lab

The second hop passes, and it is the first between two implementations rather than one plugin hiding part of another: the Mega is a chain over components and the Lab a view of `Engine`. Its presets are a table of the Mega's own controls, not a core list, which the decision's "one core list" did not foresee; the home is still one place. The test found two differences, and both were settled toward the home.

**Mono meant two things.** The Mega summed only what its engines hear; the engine summed the input in place, so its dry came out mono as well. The engine now has the Mega's meaning, because nothing chose the other (`dsp-core/src/instrument/README.md`). That changes the dry of every Lab and Reverb patch on a stereo source with Mono in.

**A control the home leaves to the player is left alone, not closed.** The Mega's presets never write Out Gain. Writing the Lab's 1.0 instead would not even be 1.0, since the host's trip through a skewed range lands one step under, so a promoted Mega preset writes every output control but that one.

## Addendum, 2026-12-20: the delays into the Mega

Two more hops pass: the Mono Delay into the Multitap, and the Multitap into the Mega. The Mega offers what the Multitap's menu offers, so the Mono Delay's presets reach it through the Multitap, each headed with its home rather than with the plugin it passed through. The Dual Delay is not among them: its two lines are the two channels at two times, and a Mega engine holds one time across both.

**Two ranges for one control round a value two ways.** The Mono Delay's Time ran to two seconds and the tap engines' to 1.2, so a time written to each came back from the host as a different float, 280 ms as 280.00006 on one. The Mono Delay now takes the tap engines' range from one function, and gave up the time past 1.2 seconds for it. A control a preset carries between plugins has one range, not two that agree.

The Lab offers the Mega's whole menu in turn, so all three lists reach it, and its null test against the Mega covers every entry.

**A sound with two homes is one with a home and an offer.** Five Mono Delay presets were also copied, figure for figure, into the Multitap's own list, from before a plugin could offer another's. They left that list and are offered there instead.

`every_mono_preset_plays_the_same_in_the_multitap`, `every_multitap_preset_plays_the_same_in_the_mega` and `every_mono_preset_plays_the_same_in_the_mega` are the evidence; `the_multitap_offers_its_own_presets_then_the_monos` and `the_mega_offers_its_own_presets_then_the_multitaps_then_the_monos` hold the order, the headings and the uniqueness of names.
