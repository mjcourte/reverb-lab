# Releasing

How a version of BitShop gets from `master` to the [releases page](https://github.com/mjcourte/reverb-lab/releases). A release is a tag, its notes and one zip per platform: Windows x86-64, and a universal macOS build carrying both architectures.

## What a version promises

The version is the one in [`crates/dsp-plugins/Cargo.toml`](../crates/dsp-plugins/Cargo.toml), which is the one a host shows. The tag is that version with a `v` in front. The other crates are not published and keep their own.

| While the version is 0.x | Bump |
| --- | --- |
| A saved session or preset may open differently: a parameter id, range or default changed, or the same settings sound different | minor, `0.1.0` to `0.2.0` |
| A new plugin or control that leaves existing sessions alone | minor |
| Fixes and drawing only | patch, `0.1.0` to `0.1.1` |

* **The notes name every change that can alter a saved session**, and which plugin it is in.
* **A CLAP id or VST3 class id never changes and is never reused**, at any version. A host finds a saved plugin by it.
* Every 0.x release is marked as a pre-release. `1.0.0` is the version that promises saved sessions keep loading and keep their sound.

## Making one

1. **Bump the version** in `crates/dsp-plugins/Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and merge it through a pull request like any other change. The first release ships the version already there.
2. **Check out the merge and run the bar.**

   ```sh
   git switch master && git pull --ff-only
   cargo xtask check
   ```

**Steps 3 to 5 happen once per platform**, on a machine of that kind, and every one of them checks out the same merge commit. A release whose two zips came from different commits describes neither.

3. **Package it.**

   ```sh
   cargo xtask package
   ```

   This refuses a tree with uncommitted changes, builds the release bundles for the machine it runs on, and writes `target/package/BitShop-<version>-<platform>.zip` with both formats, the install notes for that platform, the GPL and the notices of every dependency. It prints the commit it built. The platform is `windows-x86_64` or `macos-universal`, and on macOS it also refuses a binary that does not hold both architectures.
4. **Validate what was packaged**, with [pluginval](https://github.com/Tracktion/pluginval/releases) for the VST3 and [clap-validator](https://github.com/free-audio/clap-validator/releases) for the CLAP. Both ship macOS builds. Their executables go in `validators/`, which is gitignored. pluginval ships as an `.app` there, and its binary has to stay inside the bundle, a copy taken out of it being killed on sight for a signature that no longer matches; a symlink in `validators/` is what makes the command below read the same on both platforms.

   ```sh
   validators/pluginval --strictness-level 5 --skip-gui-tests --validate target/package/BitShop-<version>-<platform>/BitShop.vst3
   validators/clap-validator validate target/package/BitShop-<version>-<platform>/BitShop.clap
   ```

   Both exit with zero when nothing failed. clap-validator's warnings about denormals are its own cost and not the plugins' ([`dsp-bench`](../crates/dsp-bench/README.md)). A failure is fixed, or filed as an issue and named under Known problems in the notes.
5. **Play it in a host**, from the zip rather than from `target/bundled`, and on macOS install it the way `INSTALL-macos.txt` says, quarantine flag included. The validators open no editor and judge no sound, so this step is the only one that does.
   * All the plugins are listed, at the right version.
   * The Reverb, a delay and the Lab each open, pass audio and respond to a knob.
   * The host's delay compensation reads zero samples for each, which is the only place the latency the plugins report is visible.
   * A session saved with the previous release opens, and anything that differs is in the notes.
6. **Write the notes** in the shape below. `git log --merges --format=%s v<previous>..` is the raw material, not the text: a player reads this page.
7. **Publish**, naming the commit that step 3 printed on both machines.

   ```sh
   gh release create v<version> --target <commit> --prerelease --title "BitShop <version>" --notes-file <notes> \
     target/package/BitShop-<version>-windows-x86_64.zip \
     target/package/BitShop-<version>-macos-universal.zip
   ```

8. **Download each zip from the page** and check that it opens.

## The notes

```text
One or two sentences on what this release is.

## Saved sessions
What opens differently, per plugin, or "Nothing changes."

## New
## Fixed
## Known problems
## Install
Requirements in a line, per platform, then: INSTALL.txt in each zip has the steps.
```

Leave out a heading with nothing under it, except Saved sessions.

## After it is published

**A published release is never replaced.** Two files under one version make every bug report ambiguous. A bad one is fixed by the next patch version, and its notes get a first line pointing there.

**A zip passed on directly goes with a link to its release page**, where "Source code (zip)" is. The GPL entitles whoever receives the plugins to their source. [`LICENSES.md`](../LICENSES.md) says why the plugins carry that licence.

## What the macOS zip does not carry

**The builder's home folder.** A Mach-O carries two things that name the machine it was built on, and neither is reachable by the `--remap-path-prefix` that covers panic messages. The debug map is `N_OSO` entries the linker writes, naming every object file and toolchain library directory by absolute path, which is why `debug = 1` costs Windows nothing, its debug info going to a separate PDB, and cost the first macOS build 153 absolute paths. `LC_ID_DYLIB` is the second, filled in with wherever the linker happened to write the library. `package` strips the first, renames the second and signs the bundle again, then checks that nothing is left; a player loses no backtrace to it, the stripped entries pointing at object files they never had.

**A signature from a registered developer.** The bundles are ad-hoc signed, which is what the bundler does and which Gatekeeper treats as unsigned, so macOS refuses them until the quarantine flag is cleared by hand. `INSTALL-macos.txt` is the one command that does it, and it is the first thing a player on that platform meets. Signing and notarising would remove that step, and it needs a Developer ID certificate and an account to notarise through.

## Linux

Not released, and `cargo xtask package` refuses to run there. What one needs is its own arm in `package`, install notes of its own, and someone to carry out steps 4 and 5 on a machine of that kind.
