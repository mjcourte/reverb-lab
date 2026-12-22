# Writing prose

The prose rules of [`CONTRIBUTING.md`](../CONTRIBUTING.md), on a page of their own.

Accuracy comes first. Everything below is cosmetic and never overrides saying the right thing in the fewest words.

## In a code file

**Comments carry only what the code cannot** ([ADR-0011](adr/0011-comments-carry-what-code-cannot.md)). Say what is true and unobvious: a fact about the world, a mistake that would otherwise recur, a reason the obvious alternative is wrong. Diagrams, equations and citations earn their space and should not be trimmed, written so that they cannot rot, which means naming the constant rather than its value.

* **Say what the thing IS, never what it was.** No "previously", no "now", no "used to", no migration history.
* **No planning or chat artifacts.** No review references, no "as discussed", and no ticket numbers: a comment cites only a README by path and a decision by ADR number.
* **Measured figures do not belong in doc comments.** They belong in `dsp-measure`, `dsp-bench` and the READMEs that regenerate them. Trimmed reasoning goes to the folder's own README and the comment becomes a sentence plus a path.
* Plain, direct English. Avoid em-dashes; use a period or a comma, or start a new sentence. Do not stack hyphenated modifiers.
* **"Only", not "and nothing else".** A trailing "and nothing else" or "and nowhere else" after a complete statement is a prompt-instruction habit that guards a field nobody was standing in. "Only" says it in fewer words, or the sentence had already said it.
* **No rider on a complete phrase.** "The default run, and what it prints" is "The default run". A comma and a wh-clause tacked onto a heading, a summary line or a table cell says the thing twice. Drop the rider, or make it the whole line when it is the point; where both halves carry a claim, join them without the comma.
* Keep prose out of function bodies. A long doc-comment is fine only on a core type or a public API.
* One line when it fits. Two to four lines: write them directly. Five or more: a one-line summary, a blank line, then the body. Let the line length climb or fall in a gentle sequence, a growing staircase rather than a justified rectangle. The bound is the file's own convention, which here is `rustfmt.toml`'s 100.

**A comment cites a README by path, not a decision by number.** Same folder, `` `README.md` ``; another folder in the same crate, a relative path such as `` `../primitives/allpass/README.md` ``; another crate, a crate-rooted path such as `` `dsp-core/src/controls/README.md` ``. Never a markdown link in a doc comment, because a relative link resolves to nothing in rustdoc output. An `ADR-NNNN` citation always means a record in `docs/adr`, which is what makes the two forms tell apart at a glance.

## In markdown

The voice rules above carry over: say what it IS, plain direct English, no em-dashes, the fewest words. Two things are different.

**Never hard wrap.** One paragraph or one bullet is one line, however long, and the renderer wraps it. Manual wrapping gives a ragged right edge and breaks badly at any window width. The line-shape rules above are about hard-wrapped text in a code file and do not apply here. The module READMEs already follow this; the ADRs are wrapped at 100 as a legacy, so match the file you are editing rather than reflowing it.

A fenced block carries a language tag, `sh` for a command and `text` for anything that is not code, so it is highlighted rather than guessed at. A table's delimiter row is spaced, `| --- | --- |`.

**On GitHub, `#` is reserved for cross-repo references and headings.** A bare `#<n>` silently links whichever issue or pull request holds that number in the current repository, which is the wrong one as soon as anybody reads it from elsewhere. So:

* Write a reference in full, `mjcourte/reverb-lab#77`, or as a markdown link.
* **Never wrap a GitHub reference in backticks.** A code span is not hyperlinked, which defeats the point of writing the reference out.
* Never use `#` for an enumeration, a count, a list label or an ordinal. Write `No. 3`, or `item 3`, or `step 3`.
* Markdown headings are of course fine.
