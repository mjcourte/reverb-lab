# Releasing

How a version of BitShop gets from `master` to the [releases page](https://github.com/mjcourte/reverb-lab/releases). A release is a tag, a zip and its notes. The zip is for Windows x86-64, and the repository is private, so the page reaches its collaborators only.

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

3. **Package it.**

   ```sh
   cargo xtask package
   ```

   This refuses a tree with uncommitted changes, builds the release bundles, and writes `target/package/BitShop-<version>-windows-x86_64.zip` with both formats, the install notes, the GPL and the notices of every dependency. It prints the commit it built.
4. **Validate what was packaged**, with [pluginval](https://github.com/Tracktion/pluginval/releases) for the VST3 and [clap-validator](https://github.com/free-audio/clap-validator/releases) for the CLAP. Their executables go in `validators/`, which is gitignored.

   ```sh
   validators/pluginval.exe --strictness-level 5 --skip-gui-tests --validate target/package/BitShop-<version>-windows-x86_64/BitShop.vst3
   validators/clap-validator.exe validate target/package/BitShop-<version>-windows-x86_64/BitShop.clap
   ```

   Both exit with zero when nothing failed. clap-validator's warnings about denormals are its own cost and not the plugins' ([`dsp-bench`](../crates/dsp-bench/README.md)). A failure is fixed, or filed as an issue and named under Known problems in the notes.
5. **Play it in a host**, from the zip rather than from `target/bundled`. The validators open no editor and judge no sound, so this step is the only one that does.
   * All the plugins are listed, at the right version.
   * The Reverb, a delay and the Lab each open, pass audio and respond to a knob.
   * A session saved with the previous release opens, and anything that differs is in the notes.
6. **Write the notes** in the shape below. `git log --merges --format=%s v<previous>..` is the raw material, not the text: a player reads this page.
7. **Publish**, naming the commit that step 3 printed.

   ```sh
   gh release create v<version> --target <commit> --prerelease --title "BitShop <version>" --notes-file <notes> target/package/BitShop-<version>-windows-x86_64.zip
   ```

8. **Download the zip from the page** and check that it opens.

## The notes

```text
One or two sentences on what this release is.

## Saved sessions
What opens differently, per plugin, or "Nothing changes."

## New
## Fixed
## Known problems
## Install
Requirements in a line, then: INSTALL.txt in the zip has the steps.
```

Leave out a heading with nothing under it, except Saved sessions.

## After it is published

**A published release is never replaced.** Two files under one version make every bug report ambiguous. A bad one is fixed by the next patch version, and its notes get a first line pointing there.

**A zip passed to someone outside the repository goes with its source**, the "Source code (zip)" from the same release page. They cannot reach the page, and the GPL entitles them to the source of what they were given. [`LICENSES.md`](../LICENSES.md) says why the plugins carry that licence.

## macOS and Linux

Not released yet, and `cargo xtask package` refuses to run there. `cargo xtask bundle-universal dsp-plugins --release` builds the macOS bundle on a Mac. What a macOS release still needs is signing and notarising, or install notes on clearing the quarantine flag, plus its own arm in `package` and someone to carry out steps 4 and 5 on one.
