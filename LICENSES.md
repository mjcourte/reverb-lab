# Licences

This file is a map, not a licence text. The texts are `LICENSE-MIT`, `LICENSE-APACHE` and
`crates/dsp-plugins/LICENSE`.

Copyright (c) 2026 Matt Courtemanche.

This repository is under two licences, and which one applies depends only on which crate
the code is in.

| Crate | Licence | Text |
| --- | --- | --- |
| `crates/dsp-core` | MIT OR Apache-2.0, at your option | `LICENSE-MIT`, `LICENSE-APACHE` |
| `crates/dsp-measure` | MIT OR Apache-2.0, at your option | `LICENSE-MIT`, `LICENSE-APACHE` |
| `crates/dsp-bench` | MIT OR Apache-2.0, at your option | `LICENSE-MIT`, `LICENSE-APACHE` |
| `xtask` | MIT OR Apache-2.0, at your option | `LICENSE-MIT`, `LICENSE-APACHE` |
| `crates/dsp-plugins` | GPL-3.0-or-later | `crates/dsp-plugins/LICENSE` |

The split is not a preference. `nice-plug` is ISC, as `nih-plug` was, but its VST3 export
path links Steinberg's GPL-licensed VST3 interfaces, so anything built through it inherits
that. The CLAP build links none of it and carries no such restriction. `dsp-core` has no
dependencies at all and nothing host-shaped in it, so it stays permissive and reusable on
its own.

Each crate's `Cargo.toml` states its own licence, and that is the authoritative field for
tooling. The README's Licensing section is the same fact in prose, for a reader.
