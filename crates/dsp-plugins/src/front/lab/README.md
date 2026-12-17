# Lab

Every column and every preset family at once. The one front end that registers all of
`LabParams` rather than a cut of it, and the only one that is a view of `Engine` across its
whole range rather than a chain over part of the core.

It is the workbench, not a product: anything the suite can do is reachable here, and a
control that earns a panel of its own usually appears here first. The suite's other twelve
front ends are each a cut of this parameter set, so a patch built here can be read as a
recipe for which plugin actually wanted it.

It used to carry an `Application` selector that showed one slice of its columns at a time.
The slices are plugins of their own now (ADR-0053), so the selector was a menu whose every
entry led somewhere the host already lists, and it is gone.

The layout, the column widths and the height model are `../../editor/README.md`'s subject
rather than this one's, because the Lab is the panel that pushes hardest on all three: it
is the column set the window size was computed from.

There is no control list here. The Lab shows every control the other pages describe, so the
page for whichever front end owns a control is where it is explained. What is specific to
the Lab is that nothing is hidden and nothing is held at a default it cannot reach.
