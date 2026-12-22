//! `cargo xtask package`: the zip a release carries, built from a clean commit.
//!
//! The procedure around it is `docs/RELEASING.md`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const PACKAGE: &str = "dsp-plugins";

/// Everything about a release zip that the machine it is built on decides.
///
/// A table rather than a `cfg!` at each of the five places they differ, so adding a
/// platform is one entry and whoever reads one column reads the whole of that platform.
struct Target {
    /// What follows the version in the zip's name, and in the folder inside it.
    suffix: &'static str,
    /// The xtask subcommand that builds the bundles.
    bundle: &'static str,
    /// The variable holding the builder's home folder, which the remap below hides.
    home: &'static str,
    /// One per architecture in the build. Set for the target rather than through
    /// `RUSTFLAGS`, which would replace the instruction set `.cargo/config.toml` names
    /// instead of adding to it. A universal build needs both, or the slice whose variable
    /// is missing still carries the path.
    remap: &'static [&'static str],
    /// The install notes this zip carries, written into it as `INSTALL.txt`.
    install: &'static str,
    /// Copy the built bundles out of `target/bundled`, in whatever shape they take here.
    collect: fn(&Path, &str) -> nice_plug_xtask::Result<()>,
    /// Write `<name>.zip` beside `<name>`, both inside `target/package`.
    archive: fn(&Path, &str) -> nice_plug_xtask::Result<()>,
}

impl Target {
    /// What this machine builds, or a refusal naming the ones that are written.
    fn host() -> nice_plug_xtask::Result<Self> {
        if cfg!(all(windows, target_arch = "x86_64")) {
            Ok(Self {
                suffix: "windows-x86_64",
                bundle: "bundle",
                home: "USERPROFILE",
                remap: &["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"],
                install: "docs/INSTALL-windows.txt",
                collect: collect_windows,
                archive: archive_windows,
            })
        } else if cfg!(target_os = "macos") {
            Ok(Self {
                suffix: "macos-universal",
                bundle: "bundle-universal",
                home: "HOME",
                remap: &[
                    "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS",
                    "CARGO_TARGET_X86_64_APPLE_DARWIN_RUSTFLAGS",
                ],
                install: "docs/INSTALL-macos.txt",
                collect: collect_macos,
                archive: archive_macos,
            })
        } else {
            anyhow::bail!("only the Windows and macOS packages are written; see docs/RELEASING.md")
        }
    }
}

pub fn package() -> nice_plug_xtask::Result<()> {
    let target = Target::host()?;
    // The release page offers the commit's source as the source of this binary, which the
    // GPL asks for and an uncommitted edit would make false.
    if !output("git", &["status", "--porcelain"])?.is_empty() {
        anyhow::bail!("the tree has uncommitted changes, so no commit describes this build");
    }

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let crates = dependencies(&cargo)?;
    let version = &crates
        .iter()
        .find(|c| c.name == PACKAGE)
        .ok_or_else(|| anyhow::anyhow!("cargo tree did not list {PACKAGE}"))?
        .version;

    // A panic message carries the path of the source it came from, and so the builder's
    // home folder.
    let home = std::env::var(target.home)?;
    for var in target.remap {
        std::env::set_var(var, format!("--remap-path-prefix={home}=~"));
    }
    // In this process rather than through `cargo xtask`, which the flags would make relink
    // the executable that is running.
    let bundle = [target.bundle, PACKAGE, "--release"].map(String::from);
    nice_plug_xtask::main_with_args("cargo xtask", bundle)?;

    let name = format!("BitShop-{version}-{}", target.suffix);
    let out = Path::new("target/package");
    let dir = out.join(&name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;

    (target.collect)(&dir, &home)?;
    std::fs::copy(target.install, dir.join("INSTALL.txt"))?;
    std::fs::copy("crates/dsp-plugins/LICENSE", dir.join("LICENSE.txt"))?;
    std::fs::write(dir.join("THIRD-PARTY.txt"), notices(&crates)?)?;

    (target.archive)(out, &name)?;
    println!(
        "{} from {}",
        out.join(format!("{name}.zip")).display(),
        output("git", &["rev-parse", "HEAD"])?.trim()
    );
    Ok(())
}

/// A bare `.clap` beside a `.vst3` bundle holding one architecture.
fn collect_windows(dir: &Path, home: &str) -> nice_plug_xtask::Result<()> {
    let clap = std::fs::read("target/bundled/BitShop.clap")?;
    names_no_home(&clap, home)?;
    std::fs::write(dir.join("BitShop.clap"), clap)?;

    let inner = "BitShop.vst3/Contents/x86_64-win";
    std::fs::create_dir_all(dir.join(inner))?;
    std::fs::copy(
        format!("target/bundled/{inner}/BitShop.vst3"),
        dir.join(inner).join("BitShop.vst3"),
    )?;
    Ok(())
}

/// Two bundle folders, each holding one universal binary and its ad-hoc signature.
///
/// Copied whole rather than reaching for the binary inside, which is what keeps
/// `_CodeSignature` beside the code it covers and the executable bit on `Contents/MacOS`.
/// Each copy is then stripped of the two things a Mach-O carries that name the machine it
/// was built on, and signed again, since both edits invalidate what the bundler signed.
fn collect_macos(dir: &Path, home: &str) -> nice_plug_xtask::Result<()> {
    let here = Path::new(".");
    for bundle in ["BitShop.vst3", "BitShop.clap"] {
        let copied = dir.join(bundle);
        copy_tree(&Path::new("target/bundled").join(bundle), &copied)?;
        let binary = copied.join("Contents/MacOS/BitShop");
        let binary = binary.to_string_lossy().into_owned();

        // The debug map: `N_OSO` entries the *linker* writes, naming every object file and
        // toolchain library directory by absolute path. `--remap-path-prefix` is a rustc
        // flag and cannot reach them, which is why `debug = 1` is invisible here on Windows,
        // where it goes to a separate PDB, and 153 absolute paths here. Nobody loses a
        // backtrace to this: the entries point at object files a player does not have, so
        // the line numbers they lead to were never theirs to read, and the symbol names a
        // backtrace does show survive a strip of the debugging symbols alone.
        run(Command::new("strip").args(["-S", &binary]), here)?;
        // `LC_ID_DYLIB`, which the linker fills in with wherever it happened to write the
        // library. A host loads a plugin by the path it found it at, so the name inside is
        // the bundle's and nothing is resolved through it.
        run(
            Command::new("install_name_tool").args(["-id", "BitShop", &binary]),
            here,
        )?;
        run(
            Command::new("codesign").args(["-f", "-s", "-", &copied.to_string_lossy()]),
            here,
        )?;

        names_no_home(&std::fs::read(&binary)?, home)?;

        // Both architectures, or the Intel half of the universal build never happened and
        // the zip is an Apple silicon one under a name that promises more.
        let archs = output("lipo", &["-archs", &binary])?;
        for arch in ["arm64", "x86_64"] {
            if !archs.split_whitespace().any(|a| a == arch) {
                anyhow::bail!("{bundle} holds {} and not {arch}", archs.trim());
            }
        }
    }
    Ok(())
}

/// Windows' own bsdtar, by path: Git Bash puts a GNU tar in front of it, which cannot
/// write a zip.
fn archive_windows(out: &Path, name: &str) -> nice_plug_xtask::Result<()> {
    let tar = PathBuf::from(std::env::var("SystemRoot")?).join("System32/tar.exe");
    run(
        Command::new(tar).args(["-a", "-cf", &format!("{name}.zip"), name]),
        out,
    )
}

/// `ditto` rather than `zip`: it is what macOS archives bundles with, and it is what keeps
/// the executable bit and the ad-hoc signature intact on the other side of the download.
/// `--keepParent` gives the archive the one top folder the Windows zip has.
fn archive_macos(out: &Path, name: &str) -> nice_plug_xtask::Result<()> {
    run(
        Command::new("ditto").args([
            "-c",
            "-k",
            "--sequesterRsrc",
            "--keepParent",
            name,
            &format!("{name}.zip"),
        ]),
        out,
    )
}

fn run(command: &mut Command, dir: &Path) -> nice_plug_xtask::Result<()> {
    let status = command.current_dir(dir).status()?;
    if !status.success() {
        anyhow::bail!("{command:?} failed");
    }
    Ok(())
}

/// Fail if the built binary still spells out the builder's home folder.
///
/// What the remap is for, checked rather than assumed: a variable named wrong sets nothing
/// and fails silently, and the path then ships in every panic message.
fn names_no_home(binary: &[u8], home: &str) -> nice_plug_xtask::Result<()> {
    if binary.windows(home.len()).any(|w| w == home.as_bytes()) {
        anyhow::bail!("the binary names {home}, so the path remap did not take");
    }
    Ok(())
}

/// Copy a folder and everything under it, keeping each file's mode.
///
/// A few lines rather than a dependency, for one tree of plain files and folders. A symlink
/// is refused rather than followed, because following one would turn a bundle that has
/// grown one into a bundle holding two copies and no link.
fn copy_tree(from: &Path, to: &Path) -> nice_plug_xtask::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&source, &target)?;
        } else if kind.is_file() {
            std::fs::copy(&source, &target)?;
        } else {
            anyhow::bail!("{} is neither a file nor a folder", source.display());
        }
    }
    Ok(())
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Dependency {
    name: String,
    version: String,
    licence: String,
    repository: String,
    ours: bool,
}

/// Everything linked into the plugin, itself included.
fn dependencies(cargo: &str) -> nice_plug_xtask::Result<BTreeSet<Dependency>> {
    let format = "{p}|{l}|{r}";
    let args = [
        "tree",
        "-p",
        PACKAGE,
        "-e",
        "normal",
        "--prefix",
        "none",
        "--no-dedupe",
        "-f",
        format,
    ];
    output(cargo, &args)?
        .lines()
        .map(|line| {
            let mut fields = line.split('|');
            let mut next = || fields.next().unwrap_or_default().to_string();
            let (package, licence, repository) = (next(), next(), next());
            let mut words = package.split(' ');
            let name = words.next().unwrap_or_default().to_string();
            let version = words
                .next()
                .and_then(|v| v.strip_prefix('v'))
                .ok_or_else(|| anyhow::anyhow!("cannot read a version from `{line}`"))?
                .to_string();
            let ours = name.starts_with("dsp-");
            Ok(Dependency {
                name,
                version,
                licence,
                repository,
                ours,
            })
        })
        .collect()
}

/// Each dependency's licence, with the text it publishes.
///
/// Some publish none, and those are listed by the licence their manifest declares.
fn notices(crates: &BTreeSet<Dependency>) -> nice_plug_xtask::Result<String> {
    let home = std::env::var("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("USERPROFILE").map(|h| Path::new(&h).join(".cargo")))?;
    let registries: Vec<PathBuf> = std::fs::read_dir(home.join("registry/src"))?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;

    let mut text = String::from("BitShop is built from the following packages.\n");
    for c in crates.iter().filter(|c| !c.ours) {
        let folder = format!("{}-{}", c.name, c.version);
        let source = registries
            .iter()
            .map(|r| r.join(&folder))
            .find(|p| p.is_dir())
            .ok_or_else(|| anyhow::anyhow!("no source for {folder} in the cargo registry"))?;
        let rule = "=".repeat(78);
        write!(
            text,
            "\n{rule}\n{} {}\n{}\n{}\n",
            c.name, c.version, c.licence, c.repository
        )?;
        for file in licence_files(&source)? {
            let body = std::fs::read(&file)?;
            let title = file.file_name().unwrap_or_default().to_string_lossy();
            write!(
                text,
                "\n--- {title}\n\n{}\n",
                String::from_utf8_lossy(&body)
            )?;
        }
    }
    Ok(text)
}

/// The files in a package that are its licences.
///
/// A package with a `fonts` folder keeps each font's licence there as a text file named
/// for the font, so every text file in it counts.
fn licence_files(source: &Path) -> nice_plug_xtask::Result<Vec<PathBuf>> {
    const NAMES: [&str; 5] = ["licence", "license", "copying", "unlicense", "notice"];
    let named = |name: &str| NAMES.iter().any(|n| name.starts_with(n));
    let text = |name: &str| name.ends_with(".txt");

    let mut found = files_where(source, named)?;
    let fonts = source.join("fonts");
    if fonts.is_dir() {
        found.extend(files_where(&fonts, text)?);
    }
    Ok(found)
}

fn files_where(dir: &Path, wanted: impl Fn(&str) -> bool) -> nice_plug_xtask::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if entry.path().is_file() && wanted(&name) {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

pub(crate) fn output(program: &str, args: &[&str]) -> nice_plug_xtask::Result<String> {
    let out = Command::new(program).args(args).output()?;
    if !out.status.success() {
        anyhow::bail!(
            "{program} {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8(out.stdout)?)
}
