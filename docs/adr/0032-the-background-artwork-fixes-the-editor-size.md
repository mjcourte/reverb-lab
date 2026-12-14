# ADR-0032: The background artwork fixes the editor's size, and the layout is checked against it

**Status** Superseded by [ADR-0052](0052-the-background-is-generated-so-the-layout-decides-the-size.md) · **Date** 2026-12-13 · R48

> ADR-0052 reverses the direction of the constraint, because the background is generated
> now and its size is an argument. What is below was right about photographic grounds and
> is not retracted: if one arrives, its reasoning arrives with it.

## Context

The editor's size was computed from its contents: three columns at a fixed width, the
tallest column's row count, and named allowances for the preset row, the region map and
some slack. A test asserted that the modelled row counts matched the rows actually in the
source, so a section added without updating the model failed the suite rather than quietly
producing a window with content off the bottom. That worked while the window was a flat
fill.

It stops working the moment the background is a picture. A 1672x941 photograph in a window
of some other size either gets scaled — which softens every detail it was drawn sharp for,
and softens it by a different amount at every window size — or leaves part of the window
uncovered. Neither is acceptable for a finish, and R49 is a ticket about finishes.

## Decision

**The artwork is the window.** `assets::SIZE` is the size of the two background files, and
`WIDTH`/`HEIGHT` are taken from it. The layout no longer decides how big the editor is.

The computed figure does not go away; it changes job. `CONTENT_WIDTH` and `CONTENT_HEIGHT`
are what the layout needs, built from the same constants as before, and
`the_layout_fits_the_artwork` asserts they fit inside the artwork. The row-count test is
untouched and still feeds them. So the guard survives the inversion: a section added
without updating the model still fails the suite, and now a layout that outgrows the
picture fails it too.

A consequence worth stating plainly: **changing the artwork's dimensions is now a change
to the editor's size**, and replacing the artwork with files of a different size is caught
by `both_finishes_decode_at_the_window_size` rather than discovered in a host.

## Consequences

The editor opens at 1672x941 against a layout that needs 920x912, so there is a great deal
of width spare. That is not waste: R45's meters and R57's inert-control treatment both want
room, and the previous size was tight because it was derived from a layout that had grown
into it.

It remains resizable — `ResizableWindow` is still there and the host can still drag it. At
any other size the artwork is stretched, which is the cost of a photographic ground and is
why the opening size matches it exactly.

Both files are baked in with `include_bytes!` rather than read from disk. A plugin has no
reliable working directory, a VST3 bundle's `Resources` directory is not where a CLAP build
looks, and a bundle that can arrive with its artwork missing is worse than a large one. The
two decode lazily and one at a time, so a session shows one finish and pays for one.

## Alternatives rejected

**Scale the artwork to whatever the layout computes.** Softens the asset at every size and
makes the finish depend on a number that moves whenever a control is added — the thing R49
most needs to be stable.

**Tile or crop a larger ground.** Works for a texture and not for this: the grounds in R49
are compositions with light in particular places, not repeating fields.

**Drop the computed figure entirely.** It is the only thing that notices a layout growing
past its window, and the row-count test that feeds it has caught real mistakes. Keeping it
as an assertion costs two constants.
