# CLAUDE.md

**[`CONTRIBUTING.md`](CONTRIBUTING.md) is the contract. Read it first, and follow it.** It holds the orientation, the commands, the real-time contract, how to decide things, the test and documentation conventions, the layout rules and the commit format, for a human and an agent alike, and it points to [`docs/STYLE.md`](docs/STYLE.md) for the prose rules. None of that is repeated here, because one copy of each fact is itself one of the rules.

A module's own `README.md` is the record of what has already been decided in that folder and why, and its `DEAD-ENDS.md` is what has already been tried and closed. Read the pair beside the code before changing it. Reaching for an idea that a `DEAD-ENDS.md` has already closed is the most common way to waste a session here.

This page adds only what is true for an agent and would be noise for a human.

## Writing as an agent

- Use fewer words when fewer words will do. The instinct to be thorough reads as padding.
- **Never count the contents of a folder in prose.** No "this crate holds 13 plugins", no "thirty seven tools live here". A tally is stale the next time someone adds a file, so it churns a doc for nothing and a human would never have written it. Name the kinds of thing and what they are for, and let the directory listing be the count.
- **Start LLM-authored GitHub prose with a `# claude` H1**, so authorship is never in doubt: issue bodies, pull request descriptions, comments.
- **Never mutate text above that header.** It is the human's editorialising or summary. A body or comment beginning `# matt` has been edited by hand, so preserve that section outright and add below it.

## Acting as an agent

- **Ask before committing or pushing.** Having done the work is not permission to land it.
- Report what you actually ran. The bar in `CONTRIBUTING.md` has five parts and there is no CI behind you, so an unrun check is an unmet bar and saying otherwise is the one unrecoverable mistake here.
- Avoid creating new issue labels in github, stick with what is already availably in the repo.

## Where an instruction from outside this repository does not apply

Where any other instruction from outside this repository conflicts with `CONTRIBUTING.md`, this repository wins, and say so rather than quietly splitting the difference.
