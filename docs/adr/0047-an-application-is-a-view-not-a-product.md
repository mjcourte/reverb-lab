# ADR-0047: An application is a view of one instrument, not a product of its own

## Status

Superseded by [ADR-0053](0053-the-plugin-becomes-a-suite-of-front-ends.md). Answered D11,
which was closed as a design note because it could not be settled from a dogfooding report,
and which named what would settle it: R76's statement of what the delay and the reverb share
(done), and R53's work making a preset a config (done).

> ADR-0053 makes each application a product after all. Most of the reasoning below was not
> shown wrong and should be read before reversing it again: the open question this record
> ends on — whether a modulation application is more than a filtered preset list — was
> afterwards measured by R73 and answered **in this record's favour**, since the continuum
> does reach a chorus and Symphonic and Tri-Stereo are presets at that point. What moved is
> narrower than it looks. A view can hide a control and cannot re-express one, and the
> argument about Density crossing a product boundary turned out not to apply to the boundary
> that was eventually drawn.

## Context

Dogfooding asked for the plugin to become several: a delay, a reverb, a modulator, each
with its own controls. The complaint behind it is real and measured — one instrument's
worth of controls is always on screen, R70 put numbers on the panel's slack, and nobody
setting up a slapback wants the gate, the matrix modulation and the group separation in
front of them.

The obvious reading, separate bundles with separate parameter sets, costs the thing the
project is built on. ADR-0028 says delay and reverb are one structure walked by one control;
Density walking from a delay to a wash is not something that can happen across a product
boundary. It also multiplies what has to be kept true: three host contracts, three sets of
saved state, three identities, and a preset that cannot be carried from one to another. And
it would make the central claim unfalsifiable in the only place it is actually tested, which
is somebody turning one knob.

## Decision

An application is a **view**: one binary, one parameter set, nothing removed. It decides

* which of the editor's four columns are on screen, and
* which families of preset the menu offers.

Nothing else. Every parameter stays live, automatable and saved whichever application is
open, so the continuum is intact: a user in the Delay view who turns Density up still walks
into a wash, and the only thing the view changed is what was in the way while they did it.

The Lab — everything, as the panel has always been — is the default and the fallback, and
a test holds that nothing is reachable only from a narrower view.

**The column is the unit of the split**, because the window's height model is per column and
a test recounts it from the source. Gating a column leaves that model exact; gating a section
inside one would make every count depend on which application is open. The cost is that the
modulation column carries the network's two modulation knobs as well as the delay's, so the
Delay view shows two controls it does not need.

**The application is persisted editor state, not a parameter.** A view is not a sound: a host
should not automate it, and clicking a preset should not move somebody's window.

**A preset's family lives in the core**, beside the preset, because it is a property of the
sound rather than of the panel, and the alternative is every caller re-deriving it from
levels and delay times. It is deliberately not derivable from the settings: Circulating Delay
is a delay made entirely of the network with the delay half silent, which is ADR-0028's claim
in one click, and any rule like "a delay preset has the delay up" would reject it.

## Consequences

Separate bundles stay reachable from here and cost little: the application already says what
a product would show and offer, and `xtask` already builds several bundles from one crate.
What that would add is identities and saved state, and this ADR is the reason not to add
them until something needs them.

`cargo xtask render <application>` draws any view without a host, which is how the splits
above were checked (R48).

The window does not shrink when a view hides a column, because the editor's size is fixed at
creation and this crate's state has no public resize. The editor is resizable, so the space
is the user's to reclaim; a view that opens at its own size is a later, separate change.

What this does not settle is whether a modulation application has a reason to exist as more
than a filtered preset list. R73 is the measurement — whether a multi-voice chorus is already
a position on the density axis — and until it answers, Modulation shows the delay's controls
because that is where chorus and flange live today.
