# ADR-0056: The Lab is not a BitShop module, and the host calls it The Lab

**Status** Accepted · **Date** 2026-12-17 · **Amends** ADR-0055 (the `BitShop <module>` title,
for one plugin)

## Context

ADR-0055 gave every exported plugin the title `BitShop <module>`, matching its type and its
ids, so a host lists the suite together. Twelve of the thirteen are modules: one effect each,
a chain over the components that effect needs. The Lab is not. It is every column at once, the
workbench that the other twelve are cuts of, and calling it a module made it read as one more
entry in a list it is in fact the whole of.

## Decision

**The Lab's title is `The Lab`**, on its panel and in the host. `TITLE` in `front/lab` is the
one place it is spelled.

**Nothing a host stores moves.** The CLAP id `dev.bitshop.lab`, the VST3 class id
`BitShopLab000001`, the type `BitShopLab` and every parameter id are unchanged, so a saved
session still finds the plugin. The vendor is still BitShop, which is what a host groups by.

## Alternatives

**Keep `BitShop Lab` and say "The Lab" only in prose.** It keeps the pattern whole, and was the
first proposal. It was rejected because the name a player sees in the host's plugin list is
the one that matters, and a workbench listed as a module invites the reading this record
exists to correct.

## Consequences

A host that sorts by plugin name rather than by vendor files the Lab under T, away from the
other twelve. That is the cost, and the vendor column still groups them.
