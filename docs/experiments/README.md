# Experiments

The lab notebook. **What was observed, before it is a decision**, and sometimes never becoming one.

Everywhere else in this repository answers "what was decided and why": a module's `README.md` holds a decision about that module, its `DEAD-ENDS.md` holds an idea tried and closed, [`../adr/`](../adr/README.md) holds a decision governing a crate or practice, and a GitHub issue holds work not built yet. A measurement taken on a Tuesday against real material fits none of them. It lands here instead of in a commit message, which is written once and then never read again. [ADR-0076](../adr/0076-observations-are-recorded-before-they-become-decisions.md) is why.

## What a note is

**Dated, and written once.** `YYYY-MM-DD-<slug>.md`, sorted by the thing most worth sorting by. A note records what was seen on a day, so it is not rewritten in place: a later note supersedes an earlier one and says so, and the earlier one stays. A notebook rewritten in place is not a notebook. There are no numbers, because a note is not cited by number the way an ADR is.

**Allowed to be uncertain, and required to say so.** This is the one place here where "this looks like a cab resonance, unconfirmed" is the right sentence. A module README states what is; a note states what was seen and how far it can be trusted. [`../STYLE.md`](../STYLE.md) otherwise applies unchanged.

**Carrying its own material.** Instrument, what was played, sample rate, length, and whether a partner recording exists, in enough detail to understand the source without the file. There is no catalogue, so the same sample is described again in each note that uses it. `samples/` is gitignored and stays that way.

**Arguing from data, not from pictures.** A note names the command that produced its figures and commits the data behind any figure it argues from, in `data/` beside it. A picture is disposable and belongs in `out/`, which is gitignored: a committed picture of a take nobody else has cannot be checked against anything, where a three-kilobyte CSV reproduces the whole argument with the audio absent.

**Saying what it could not settle.** The question left open and what would answer it. This is what stops the next person running the same comparison expecting a different answer.

## What a note is not

A note is not a decision. If it says what was **chosen**, it belongs in a module README or an ADR; if it says what was **seen**, it belongs here. When a note does yield a decision, the decision goes to its proper home and the note gains a line pointing at it. Nothing is moved and nothing is deleted: a decision records what was chosen, a note records what was seen.

The rule in [`../../CONTRIBUTING.md`](../../CONTRIBUTING.md) against inflating documentation volume does not reach this directory. It keeps a record proportionate to the code it describes, and a note describes no code.

## Layout

A topic is one page until its record outgrows one, which is the rule a component's record already follows, and then it becomes a folder.

```text
docs/experiments/
  <topic>.md                     a topic with one note and no data
  <topic>/
    YYYY-MM-DD-<slug>.md
    data/<figure>.csv
```

## Topics

| Topic | What is being looked at |
| --- | --- |
| [`cloud-reverb/`](cloud-reverb/) | what a hardware cloud reverb does, control by control, and how near the Lab gets |
| [`resonance/`](resonance/) | what the detector finds in real material and what that says about suppressing it |
