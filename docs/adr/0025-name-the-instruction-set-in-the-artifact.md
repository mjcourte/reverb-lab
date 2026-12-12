# ADR-0025: Build for an explicit instruction set, and name it in the artifact

**Status** Accepted · **Date** 2026-12-12

## Context

`.cargo/config.toml` carried `rustflags = ["-C", "target-cpu=native"]`, with a comment
beside it: "Rocket Lake host: AVX-512 available. Drop this if you ever need portable
binaries." They were needed the first time a bundle left the machine.

A Cubase 15.0.6 minidump from another machine showed exception `c000001d`, illegal
instruction, at `reverb_plugin+0xfaff2`:

```text
  62 f1 56 08 7b f0    vcvtusi2ss xmm6,xmm5,eax
```

The `62` prefix is EVEX, so that is an AVX-512 encoding — `vcvtusi2ss` converts an
unsigned integer to an `f32`, which without AVX-512 takes a longer sequence. The reporting
CPU was family 6 model 165, Comet Lake, which has AVX2 but no AVX-512. The build host is
family 6 model 167, Rocket Lake, which has it. The plugin ran here and could not run
there.

It was not one unlucky instruction. Disassembling the bundle that shipped: 69
`vcvtusi2ss` and 3397 uses of a `zmm` register. The process lasted 31 seconds.

## Decision

Two things.

**The default is `x86-64-v3`** — AVX2 and FMA — so anything built without thinking about
it can be handed to someone else. Verified by disassembly: zero AVX-512 instructions,
with 26340 `ymm` uses remaining, so the vectorisation is still there.

**`cargo xtask bundle-variants` builds one bundle per level, named for it**:
`reverb-lab-avx2` at `x86-64-v3` and `reverb-lab-avx512` at `x86-64-v4`. The name states
the requirement, so choosing wrongly is visible rather than a crash.

Explicit levels, not `native`. A native build is tied to whoever ran it, which is both the
bug above and a reproducibility problem: the same source produces different instructions
on different machines, and nothing in the artifact records which.

## Alternatives

**Keep `native` and tell people to build it themselves.** Rejected. It makes every binary
unshareable, which is what the comment already warned about and nobody acted on until a
crash dump arrived.

**Baseline `x86-64` for the default.** Rejected as further than needed. AVX2 is 2013 and
later, and the affected machine has it; the cost is losing 26340 vectorised instructions
to protect CPUs a DAW of this vintage is unlikely to be running.

**Runtime detection, one binary.** The right answer eventually, and much more work:
dispatching per-feature means either multiversioning the hot paths or compiling them
twice and choosing a function pointer, and ADR-0010 already deferred hand-written SIMD
until its cost was justified. Two named artifacts solve the crash now and do not block it.

**Separate plugin ids per variant, so both can be installed.** Rejected. Distinct ids make
them different plugins to the host, so a project saved with one would not open with the
other. They deliberately share a VST3 class id and a CLAP id, which means they are
interchangeable but must not both be installed — the bundler prints that.

## Consequences

The build is reproducible across machines for the first time, and a measurement taken on
one host means something on another.

Everything measured in this repository before now was built with `native`, so the change
puts every published figure in question. Checked rather than assumed: the whole
`--regions` table — echo density over three windows, brightness, mixing time and decay for
all nine landmarks — is identical to every digit it quotes. AVX-512 and AVX2 need not
reduce in the same order, so this was worth confirming, but nothing moved at the precision
the repository reports.

A third artifact is not free: each level needs its own target directory, since changing
`RUSTFLAGS` invalidates the whole cache.

## Evidence

The dump, read with `cdb -z <dump> -c '.exr -1; .ecxr'`. Instruction-set audits with
`objdump -d`, counting `vcvtusi2ss`, `zmm` and `ymm` in each artifact. Feature sets per
level from `rustc --print cfg -C target-cpu=<level>`.
