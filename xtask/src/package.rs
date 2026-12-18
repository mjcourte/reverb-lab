//! `cargo xtask package`: the zip a release carries, built from a clean commit.
//!
//! The procedure around it is `docs/RELEASING.md`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const PACKAGE: &str = "dsp-plugins";

pub fn package() -> nice_plug_xtask::Result<()> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        anyhow::bail!("only the Windows x86-64 package is written; see docs/RELEASING.md");
    }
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
    // home folder. Set for the target rather than through `RUSTFLAGS`, which would replace
    // the instruction set `.cargo/config.toml` names instead of adding to it.
    let home = std::env::var("USERPROFILE")?;
    std::env::set_var(
        "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS",
        format!("--remap-path-prefix={home}=~"),
    );
    // In this process rather than through `cargo xtask`, which the flags would make relink
    // the executable that is running.
    let bundle = ["bundle", PACKAGE, "--release"].map(String::from);
    nice_plug_xtask::main_with_args("cargo xtask", bundle)?;

    let name = format!("BitShop-{version}-windows-x86_64");
    let out = Path::new("target/package");
    let dir = out.join(&name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;

    let clap = std::fs::read("target/bundled/BitShop.clap")?;
    if clap.windows(home.len()).any(|w| w == home.as_bytes()) {
        anyhow::bail!("the binary names {home}, so the path remap did not take");
    }
    std::fs::write(dir.join("BitShop.clap"), clap)?;
    let inner = "BitShop.vst3/Contents/x86_64-win";
    std::fs::create_dir_all(dir.join(inner))?;
    std::fs::copy(
        format!("target/bundled/{inner}/BitShop.vst3"),
        dir.join(inner).join("BitShop.vst3"),
    )?;
    std::fs::copy("docs/INSTALL.txt", dir.join("INSTALL.txt"))?;
    std::fs::copy("crates/dsp-plugins/LICENSE", dir.join("LICENSE.txt"))?;
    std::fs::write(dir.join("THIRD-PARTY.txt"), notices(&crates)?)?;

    // Windows' own bsdtar, by path: Git Bash puts a GNU tar in front of it, which cannot
    // write a zip.
    let tar = PathBuf::from(std::env::var("SystemRoot")?).join("System32/tar.exe");
    let zip = format!("{name}.zip");
    let status = Command::new(tar)
        .args(["-a", "-cf", &zip, &name])
        .current_dir(out)
        .status()?;
    if !status.success() {
        anyhow::bail!("tar could not write {zip}");
    }
    println!(
        "{} from {}",
        out.join(zip).display(),
        output("git", &["rev-parse", "HEAD"])?.trim()
    );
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

fn output(program: &str, args: &[&str]) -> nice_plug_xtask::Result<String> {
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
