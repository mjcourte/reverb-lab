# ADR-0077: A plugin offers every preset it plays the same as the plugin that owns it

**Status** Accepted · **Date** 2026-12-20 · **Supersedes** the clause of ADR-0053 that a preset is offered by one front end only. The rest of ADR-0053 stands, including that a preset belongs to one.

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

`every_reverb_preset_plays_the_same_in_the_lab` in `dsp-plugins/src/front/lab/tests.rs`, which also requires each preset to move the Lab off its opening sound, so that a load that wrote nothing cannot pass. `the_lab_offers_its_own_presets_then_the_reverbs` holds the order and the uniqueness of names.
