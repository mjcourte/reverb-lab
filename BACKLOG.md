# Backlog

The backlog now lives in **[GitHub issues](https://github.com/mjcourte/reverb-lab/issues)**.
This file is kept as a signpost, because the code, the module READMEs, the ADRs and every
commit message refer to tickets by their `R##`, `D##`, `S##` and `P##` identifiers, and those
identifiers did not change.

## Finding a ticket

The identifier is the issue's title prefix, not its issue number — GitHub numbers issues and
pull requests in one sequence, so the two were never going to line up. Search by prefix:

```
gh issue list --search "R22 in:title" --state all
gh issue view 40
```

The reasoning behind what is already built is in each module's own `README.md`, with
`docs/adr/` holding the dozen decisions that span crates; issues hold what is not built yet.
An item is **ready** only if the design question behind it is settled and the measurement to
validate it already exists.

## How the two axes became labels

The two axes are deliberately kept apart, and both are now labels rather than headings.

The **epic** says what kind of work it is, and each has a tracking issue that carries the
epic's own reasoning about what is left and what blocks what:

| Epic | Label | Tracking issue |
| --- | --- | --- |
| The editor | `epic: editor` | [#47](../../issues/47) |
| New modules | `epic: modules` | [#48](../../issues/48) |
| Algorithmic and checks | `epic: algorithmic` | [#49](../../issues/49) |
| Performance | `epic: performance` | — |

Performance has its own label rather than sitting inside an epic, because a speed-up is not
an enhancement to what the thing does. A handful of items genuinely straddle two epics; each
is labelled with the one that owns most of its work, with the other half called out in the
issue.

The **state** says how settled an item is:

- `ready` — the design question is settled and the measurement exists. Open.
- `stretch` — wanted, but not next. Open, so it stays visible.
- `design-note` — a question asked and answered, kept because it was asked. Closed as not
  planned, since nothing in it is waiting to be built. Reopen if the question reopens.

Within an epic the ordering rule still holds: nothing comes before what blocks it, and
otherwise smallest scope first, with blocking relationships stated in the issue.

## Filing a new one

Give it the next free identifier in its series as a title prefix, so the prose in the code
can keep citing it, and label it with one epic plus one state. `dogfood.txt` still holds raw
batched play-testing notes, which get triaged into issues from there.
