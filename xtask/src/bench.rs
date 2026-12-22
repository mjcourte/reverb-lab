//! `cargo xtask bench <core|plugin> [-- criterion args]`: run a `dsp-bench` target and keep
//! what it measured in `crates/dsp-bench/results/<machine>.csv`.
//!
//! The machine is named from its CPU and OS, so a run only ever writes the file of the
//! host it ran on. A run merges: the rows it measured are replaced and every other row is
//! kept with the date and commit it was last measured at.

use crate::package::output;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

const RESULTS: &str = "crates/dsp-bench/results";
const HEADER: &str = "row,ns_per_sample,low,high,date,commit";

pub fn bench() -> nice_plug_xtask::Result<()> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let (target, rest) = match args.split_first() {
        Some((t, rest)) if t == "core" || t == "plugin" => (t.as_str(), rest),
        _ => anyhow::bail!("usage: cargo xtask bench <core|plugin> [-- criterion args]"),
    };
    // Every path below is the workspace's, wherever the command was typed.
    std::env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let machine = machine()?;

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut command = Command::new(&cargo);
    command.args(["bench", "-p", "dsp-bench", "--bench", target]);
    if target == "core" {
        command.arg("--no-default-features");
    }
    let started = SystemTime::now();
    if !command.args(rest).status()?.success() {
        anyhow::bail!("cargo bench failed, so nothing was recorded");
    }

    let measured = collect(Path::new("target/criterion"), started)?;
    if measured.is_empty() {
        anyhow::bail!("the run wrote no estimates, so nothing was recorded");
    }
    let stamp = format!("{},{}", today(), commit()?);
    let file = PathBuf::from(format!("{RESULTS}/{machine}.csv"));
    let mut rows = read(&file)?;
    let kept = rows.keys().filter(|k| !measured.contains_key(*k)).count();
    let updated = measured.len();
    for (id, figures) in measured {
        rows.insert(id, format!("{figures},{stamp}"));
    }
    std::fs::create_dir_all(RESULTS)?;
    let mut text = format!("{HEADER}\n");
    for (id, rest) in &rows {
        text.push_str(&format!("{},{rest}\n", quote(id)));
    }
    std::fs::write(&file, text)?;
    println!("{}: {updated} rows measured, {kept} kept", file.display());
    Ok(())
}

/// `full_id` to `ns,low,high`, from every estimate this run wrote.
///
/// A run writes to `new/`, and with `--save-baseline` to the baseline's folder as well or
/// instead, so one row can appear twice and `new/` wins.
fn collect(dir: &Path, since: SystemTime) -> nice_plug_xtask::Result<BTreeMap<String, String>> {
    let mut found: BTreeMap<String, (bool, String)> = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            }
        }
        let estimates = dir.join("estimates.json");
        let benchmark = dir.join("benchmark.json");
        if !benchmark.is_file() || !fresh(&estimates, since) {
            continue;
        }
        let id = json(&benchmark)?["full_id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("{} has no full_id", benchmark.display()))?
            .to_owned();
        // The estimate Criterion prints as `time:`, so the file and the terminal agree.
        let all = json(&estimates)?;
        let typical = if all["slope"].is_null() {
            &all["mean"]
        } else {
            &all["slope"]
        };
        let figure = |v: &serde_json::Value| v.as_f64().map(|x| format!("{x:.2}"));
        let figures = figure(&typical["point_estimate"])
            .zip(figure(&typical["confidence_interval"]["lower_bound"]))
            .zip(figure(&typical["confidence_interval"]["upper_bound"]))
            .map(|((m, l), h)| format!("{m},{l},{h}"))
            .ok_or_else(|| anyhow::anyhow!("{} has no estimate", estimates.display()))?;
        let is_new = dir.file_name().is_some_and(|n| n == "new");
        if found.get(&id).is_none_or(|(had_new, _)| is_new && !had_new) {
            found.insert(id, (is_new, figures));
        }
    }
    Ok(found.into_iter().map(|(id, (_, f))| (id, f)).collect())
}

fn fresh(path: &Path, since: SystemTime) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t >= since)
}

fn json(path: &Path) -> nice_plug_xtask::Result<serde_json::Value> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

/// The rows already on file, keyed by id, each holding everything after the id.
fn read(file: &Path) -> nice_plug_xtask::Result<BTreeMap<String, String>> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(BTreeMap::new());
    };
    let mut rows = BTreeMap::new();
    for line in text.lines().skip(1).filter(|l| !l.is_empty()) {
        let (id, rest) = unquote(line)
            .ok_or_else(|| anyhow::anyhow!("{}: cannot read `{line}`", file.display()))?;
        rows.insert(id, rest.to_owned());
    }
    Ok(rows)
}

/// A row id as a CSV field: quoted when it holds a comma, as `32 voices, unison` does.
fn quote(id: &str) -> String {
    if id.contains([',', '"']) {
        format!("\"{}\"", id.replace('"', "\"\""))
    } else {
        id.to_owned()
    }
}

/// The first field of a line and what follows its comma.
fn unquote(line: &str) -> Option<(String, &str)> {
    let Some(body) = line.strip_prefix('"') else {
        let (id, rest) = line.split_once(',')?;
        return Some((id.to_owned(), rest));
    };
    let mut id = String::new();
    let mut chars = body.char_indices();
    while let Some((i, c)) = chars.next() {
        if c != '"' {
            id.push(c);
        } else if body[i + 1..].starts_with('"') {
            id.push('"');
            chars.next();
        } else {
            return Some((id, body[i + 1..].strip_prefix(',')?));
        }
    }
    None
}

/// The host as a file name, from the CPU's brand string and the OS: so
/// `11th Gen Intel(R) Core(TM) i7-11700 @ 2.50GHz` on Windows is
/// `11th-gen-intel-core-i7-11700-windows`.
fn machine() -> nice_plug_xtask::Result<String> {
    let brand = if cfg!(windows) {
        let key = r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0";
        let out = output("reg", &["query", key, "/v", "ProcessorNameString"])?;
        out.lines()
            .find_map(|l| l.split_once("REG_SZ").map(|(_, v)| v.trim().to_owned()))
    } else if cfg!(target_os = "macos") {
        Some(
            output("sysctl", &["-n", "machdep.cpu.brand_string"])?
                .trim()
                .to_owned(),
        )
    } else {
        std::fs::read_to_string("/proc/cpuinfo")?
            .lines()
            .find_map(|l| l.strip_prefix("model name"))
            .and_then(|l| l.split_once(':'))
            .map(|(_, v)| v.trim().to_owned())
    };
    let brand = brand
        .filter(|b| !b.is_empty())
        .ok_or_else(|| anyhow::anyhow!("cannot read this machine's CPU name"))?;
    Ok(slug(&format!("{brand} {}", std::env::consts::OS)))
}

fn slug(name: &str) -> String {
    let lower = name.to_lowercase();
    let (head, tail) = lower.split_once('@').unwrap_or((&lower, ""));
    // What follows the `@` is the clock and then the OS appended above; keep the OS.
    let os = tail.rsplit(' ').next().unwrap_or("");
    let text = format!("{head} {os}")
        .replace("(r)", " ")
        .replace("(tm)", " ");
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && *w != "cpu")
        .collect::<Vec<_>>()
        .join("-")
}

/// The commit measured, marked `-dirty` when the tree differs from it outside the results.
fn commit() -> nice_plug_xtask::Result<String> {
    let hash = output("git", &["rev-parse", "--short", "HEAD"])?
        .trim()
        .to_owned();
    let status = output("git", &["status", "--porcelain"])?;
    let dirty = status
        .lines()
        .any(|l| !l.get(3..).unwrap_or("").starts_with(RESULTS));
    Ok(if dirty { format!("{hash}-dirty") } else { hash })
}

/// Today as `YYYY-MM-DD` in UTC, by Howard Hinnant's `civil_from_days`.
fn today() -> String {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
