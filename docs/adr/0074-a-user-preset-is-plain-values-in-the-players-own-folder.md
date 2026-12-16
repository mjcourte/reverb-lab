# 0074 — A user preset is plain values in the player's own folder, and carries the parameters the host cannot see

## Status

Accepted.

## Context

The factory presets are a table in the source: a `Preset` literal per name, or for the Lab
and the Reverb a `dsp_core::Settings` the engine resolves (ADR-0045). That is right for
presets that ship, because they are reviewed, measured and versioned with the code. It is
no use at all to a player who wants to keep the sound they just made.

Three things had to be decided before any of it could be written, and each had an obvious
answer that was wrong.

**Where the files go.** The obvious place is beside the `.vst3`, which is where a good deal
of plugin documentation still says to put them. On Windows the usual install path is under
Program Files, which is not writable by the DAW, so every save would fail for most players
on the platform most of them use. The two formats also install to different places from one
build, so "beside the plugin" is not even one location.

**What a stored value is.** Parameters are normalised internally, and storing the normalised
value is one less conversion. But a normalised value only means something against the range
it was taken from, and ranges change: the delay time range went from 1.2 to 2 seconds during
this project, which would have moved every preset saved before it without any sign that
anything had happened.

**Which parameters a preset holds.** The natural answer is the plugin's `param_map`, which
is what the host sees and what the wrapper's own state serialisation uses. The Reverb's
`param_map` is deliberately smaller than what the plugin owns: it holds the network shape
and the gate in *held* groups, invisible to the host, because a parameter no panel draws is
one the player cannot see but the host could still automate.

## Decision

Presets are JSON files under the platform's per-user data directory —
`%LOCALAPPDATA%\BitShop\presets\<plugin>\` and its macOS and XDG equivalents — one folder
per front end, because the eleven plugins share a binary and a bundle but not a parameter
set.

A file stores **plain** values, each written as the shortest text that reads back as the
same number. A preset is then a statement about the instrument — 350 milliseconds — rather
than about a range that may not survive, which is the same argument ADR-0045 makes for
factory presets being settings rather than parameter positions.

A preset carries **every** parameter the front end owns, held groups included, and an id the
file does not carry is set to its **default** rather than left alone. Both halves are the
sparse-preset argument from the factory table: a preset that leaves anything where the last
one put it sounds different depending on what you tried before it.

Held parameters are written straight to the parameter rather than through the host. This is
not an optimisation. The wrapper resolves a parameter to a host hash through the map the
plugin exposed; a held parameter is not in it, so `raw_set_parameter_normalized` takes an
unknown-parameter branch that is a debug assertion and otherwise does nothing. Sent through
the host, a held parameter is dropped in silence, and in a release build the only symptom is
a preset that recalls everything except the settings nobody can see. Their smoothers are
woken by hand for the same reason `wake_held_smoothers` exists.

## Consequences

The store is in `dsp-plugins`, not `dsp-core`. `dsp-core` has no dependencies at all and
knows nothing about parameters or files, and this is entirely about both.

One widget serves all eleven front ends. Drawn as a row of controls it came to four hundred
points of header, which the Lab can afford and the Spring — five hundred points wide in
total — cannot, so it is one button that opens a panel. Eleven copies of a preset picker is
how the Reverb's factory picker came to compare against a snapshot taken a frame too early
and show nothing for weeks; there is no per-plugin behaviour here to justify a second copy.

The JSON is written and read by hand rather than through `serde`, which is already in the
tree. The format is a flat map of string to number with three header fields, the reader
takes what it recognises and ignores the rest, and a derive would have brought a schema to
keep in step with no parsing problem to solve.

Saving over a name is editing a preset, so there is no Edit control. Deleting asks once,
because it is the only action in the panel that the panel cannot undo.
