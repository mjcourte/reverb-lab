//! Presets the player saves, as files on their own disk.
//!
//! The factory presets are a table in the source: named points someone chose, measured, and
//! shipped. These are the other kind: whatever the player arrived at, under whatever name
//! they want, and almost every decision here follows from that one difference.
//!
//! **Not beside the plugin.** The obvious place is next to the `.vst3`, and it is the wrong
//! one: on Windows that is usually `C:\Program Files\Common Files\VST3`, which needs an
//! administrator to write to, so saving would fail for most players on most machines. It
//! would also split the VST3's presets from the CLAP's, when the two are one build sharing
//! every parameter id. So these live in the player's own data directory, which is writable
//! by definition, and both formats see the same files.
//!
//! **One folder per front end.** A `ldecay` means something to the Reverb and nothing to
//! the Tremolo, so a flat folder would offer every plugin presets it cannot load.
//!
//! **Plain values, not normalized ones.** A normalized value is a position on a range, so
//! it only means what it meant while that range is unchanged, and ranges do change here:
//! the delay times went from 1.2 s to 2 s, which would have quietly moved every saved
//! preset that used them. A plain value is the figure itself, and 350 ms stays 350 ms. It
//! is also what `nice-plug` stores in its own state, for the same reason.
//!
//! **Every parameter, held groups included.** A front end's `param_map` is what the *host*
//! sees, which on some panels is deliberately less than what the plugin owns (the Reverb
//! holds four network controls and a gate). A preset that skipped those would recall
//! differently depending on what was loaded before it, which is not a preset.
//!
//! Those held parameters cannot be set through the host, which does not know them: see
//! [`apply_held`] for what the wrapper does instead, which is nothing, quietly.
//!
//! A parameter the file does not mention is set to its **default**, not left alone, for the
//! same reason: a file written before a control existed should give the same sound today as
//! it did then, not that sound plus whatever the last patch left in the new control.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nice_plug::prelude::*;

/// What a preset file is, and what a reader may assume about it.
///
/// Bumped only when an older reader would get a *wrong* answer from a newer file, which is
/// not the same as the file having changed: a parameter added to the plugin changes every
/// file written afterwards and breaks nothing, because an unknown id is skipped and a
/// missing one takes its default.
const FORMAT: u32 = 1;

/// Where one front end's presets live.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// The folder for one front end, created if it is not there yet.
    ///
    /// `key` is the front end's own short name and becomes a folder, so it is checked the
    /// same way a preset name is: this is a path built from a string, and the only safe
    /// assumption about a string used as a path is that it is hostile.
    pub fn for_plugin(key: &str) -> Option<Self> {
        let key = safe_file_name(key)?;
        let dir = data_root()?.join("presets").join(key);
        fs::create_dir_all(&dir).ok()?;
        Some(Self { dir })
    }

    /// Where the files are, for a player who wants to see them.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Every preset name on disk, sorted, case-insensitively.
    ///
    /// Read from the directory each time rather than cached, because the player may well
    /// be in there moving files around: a preset is a file and files are theirs.
    pub fn list(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| {
                e.path()
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_owned)
            })
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    /// Whether a preset of this name is already on disk.
    pub fn exists(&self, name: &str) -> bool {
        self.path(name).is_some_and(|p| p.is_file())
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        let name = safe_file_name(name)?;
        Some(self.dir.join(format!("{name}.json")))
    }

    /// Write the given values under `name`, replacing any file already there.
    pub fn save(&self, name: &str, plugin: &str, values: &BTreeMap<String, f32>) -> io::Result<()> {
        let path = self.path(name).ok_or_else(bad_name)?;
        fs::write(&path, to_json(name, plugin, values))
    }

    /// Read a preset back. An unreadable or malformed file reads as absent rather than as
    /// an error to show: the player can see the folder, and a dialog about a file they are
    /// mid-edit is noise.
    pub fn load(&self, name: &str) -> Option<BTreeMap<String, f32>> {
        let path = self.path(name)?;
        from_json(&fs::read_to_string(path).ok()?)
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        let path = self.path(name).ok_or_else(bad_name)?;
        fs::remove_file(path)
    }

    /// Rename, refusing to write over a preset that is already there.
    ///
    /// Refuses rather than asks, because the one thing a rename must not do is lose the
    /// preset at the destination; the panel can offer an overwrite as its own action.
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let from = self.path(from).ok_or_else(bad_name)?;
        let to = self.path(to).ok_or_else(bad_name)?;
        if to.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a preset of that name is already saved",
            ));
        }
        fs::rename(from, to)
    }
}

fn bad_name() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "that name cannot be a file")
}

/// The player's own data directory, by the convention of each platform.
///
/// Spelled out rather than taken from a crate: it is three environment variables and a
/// fallback, and a dependency for that would be the larger thing to carry.
fn data_root() -> Option<PathBuf> {
    let vendor = "BitShop";
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(vendor))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join("Library/Application Support")
                .join(vendor)
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|d| d.join(vendor))
    }
}

/// A player's name turned into a file name, or `None` if nothing usable is left.
///
/// Everything outside the allowed set becomes a space, which keeps a readable name readable
/// rather than turning it into escapes. The checks that follow are the ones that matter:
///
/// * `.` and `..` would name the folder itself or its parent.
/// * A separator anywhere would let a name reach outside the folder, so none survives the
///   filter above, and this is the only reason that filter is a whitelist and not a list
///   of characters to strip.
/// * Windows refuses to create a file named for a device, whatever the extension, and has
///   since DOS. A preset called `CON` would simply fail to save.
/// * A trailing dot or space is dropped silently by Windows, so `My Patch.` and `My Patch`
///   would be one file under two names.
fn safe_file_name(name: &str) -> Option<String> {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];

    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '(' | ')' | '\'') {
                c
            } else {
                ' '
            }
        })
        .collect();
    // Runs of spaces collapse, so two names that differ only in spacing are one file and
    // the player is not given two entries that look identical.
    let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");

    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if RESERVED.contains(&trimmed.to_ascii_uppercase().as_str()) {
        return None;
    }
    Some(trimmed)
}

/// Every parameter these groups own, by id, as plain values.
///
/// Takes the groups rather than one `Params` because a front end's held groups are by
/// definition not reachable from its `param_map`, which is the whole point of holding them.
pub fn capture(groups: &[&dyn Params]) -> BTreeMap<String, f32> {
    let mut out = BTreeMap::new();
    for group in groups {
        for (id, ptr, _) in group.param_map() {
            // Safe: the parameter set outlives this call.
            out.insert(id, unsafe { ptr.unmodulated_plain_value() });
        }
    }
    out
}

/// Write the values back through the host, so it records them as the player's own edits.
///
/// A parameter the file does not carry is set to its default. See the module header: a
/// preset that left unmentioned controls alone would sound like itself plus whatever came
/// before it.
///
/// `locked` is skipped outright: a send holds its levels against a user preset as it does
/// against the factory list.
pub fn apply(
    values: &BTreeMap<String, f32>,
    exposed: &[&dyn Params],
    held: &[&dyn Params],
    locked: &[ParamPtr],
    setter: &ParamSetter,
) {
    for group in exposed {
        for (id, ptr, _) in group.param_map() {
            if locked.contains(&ptr) {
                continue;
            }
            // Safe: as above.
            unsafe {
                let normalized = normalized_for(&id, ptr, values);
                setter.raw_context.raw_begin_set_parameter(ptr);
                setter
                    .raw_context
                    .raw_set_parameter_normalized(ptr, normalized);
                setter.raw_context.raw_end_set_parameter(ptr);
            }
        }
    }
    apply_held(values, held);
}

/// Set the parameters the host does not know about, without telling it.
///
/// A held group is absent from the plugin's `param_map`, so the wrapper cannot find a
/// parameter hash for it: `raw_set_parameter_normalized` takes its unknown-parameter
/// branch, which is a debug assertion and otherwise **does nothing at all**. Sending a
/// held parameter through the host therefore drops it silently, and in a release build
/// the only symptom is a preset that recalls everything except the settings nobody can
/// see. They are written straight to the parameter instead, which is sound here for the
/// same reason the gesture is pointless: nothing outside the plugin has a handle on them.
///
/// The smoother is woken by hand for the same reason `wake_held_smoothers` exists, a
/// held parameter is never walked by the wrapper, so nothing else will do it.
pub fn apply_held(values: &BTreeMap<String, f32>, held: &[&dyn Params]) {
    for group in held {
        for (id, ptr, _) in group.param_map() {
            // Safe: as above.
            unsafe {
                let normalized = normalized_for(&id, ptr, values);
                ptr._internal_set_normalized_value(normalized);
                ptr._internal_update_smoother(SAMPLE_RATE_FOR_WAKING, true);
            }
        }
    }
}

/// What a parameter should be set to, or its default when the file does not carry it.
///
/// # Safety
///
/// `ptr` must point at a live parameter, as every `param_map` entry does.
unsafe fn normalized_for(id: &str, ptr: ParamPtr, values: &BTreeMap<String, f32>) -> f32 {
    let normalized = match values.get(id) {
        Some(plain) => unsafe { ptr.preview_normalized(*plain) },
        None => unsafe { ptr.default_normalized_value() },
    };
    normalized.clamp(0.0, 1.0)
}

/// Any rate will do: `reset` is true, so the smoother jumps to the value rather than
/// gliding to it, and the rate only matters for a glide.
const SAMPLE_RATE_FOR_WAKING: f32 = 48_000.0;

/// Whether the live parameters still match what was loaded.
///
/// Compared as plain values with a tolerance, because the trip out through the host and
/// back is not bit-exact: a normalized value is stored as a float, converted to plain for
/// the file and back again, and asking for equality after that would clear a preset's name
/// the instant it was loaded.
///
/// A `locked` control is not compared, because `apply` did not write it.
pub fn still_applies(
    values: &BTreeMap<String, f32>,
    groups: &[&dyn Params],
    locked: &[ParamPtr],
) -> bool {
    groups.iter().all(|group| {
        group.param_map().into_iter().all(|(id, ptr, _)| {
            if locked.contains(&ptr) {
                return true;
            }
            // Safe: as above.
            let live = unsafe { ptr.unmodulated_plain_value() };
            match values.get(&id) {
                Some(saved) => (live - saved).abs() <= 1e-4 * saved.abs().max(1.0),
                None => true,
            }
        })
    })
}

/// The file, written by hand.
///
/// By hand rather than through `serde` because the shape is four fields and a flat map of
/// numbers, and a derive would mean a type that exists only to be a file. The escaping is
/// the part worth care, and `safe_file_name` has already reduced what can reach it: ids are
/// ours and the name is alphanumeric by the time it arrives.
fn to_json(name: &str, plugin: &str, values: &BTreeMap<String, f32>) -> String {
    let mut s = String::with_capacity(64 + values.len() * 24);
    s.push_str("{\n  \"format\": ");
    s.push_str(&FORMAT.to_string());
    s.push_str(",\n  \"plugin\": \"");
    s.push_str(&escape(plugin));
    s.push_str("\",\n  \"name\": \"");
    s.push_str(&escape(name));
    s.push_str("\",\n  \"params\": {\n");
    for (i, (id, value)) in values.iter().enumerate() {
        s.push_str("    \"");
        s.push_str(&escape(id));
        s.push_str("\": ");
        // Rust writes a float as the shortest text that reads back as the same number,
        // which is what a round trip needs; `{:?}` over `{}` only for the trailing `.0`,
        // which keeps a whole number looking like a float in the file. A non-finite value
        // is not JSON at all, so it is stored as zero; no parameter here makes one.
        if value.is_finite() {
            s.push_str(&format!("{value:?}"));
        } else {
            s.push('0');
        }
        if i + 1 < values.len() {
            s.push(',');
        }
        s.push('\n');
    }
    s.push_str("  }\n}\n");
    s
}

fn escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '"' => vec!['\\', '"'],
            '\\' => vec!['\\', '\\'],
            c if (c as u32) < 0x20 => vec![' '],
            c => vec![c],
        })
        .collect()
}

/// Read the `params` map back out.
///
/// Deliberately narrow: it looks for the one object this writes and reads `"id": number`
/// pairs out of it. A general parser would be a larger thing to own and to test than the
/// format needs, and anything it accepted beyond this would be a shape nothing writes.
fn from_json(text: &str) -> Option<BTreeMap<String, f32>> {
    let start = text.find("\"params\"")?;
    let open = text[start..].find('{')? + start;
    let close = text[open..].find('}')? + open;
    let body = &text[open + 1..close];

    let mut out = BTreeMap::new();
    for pair in body.split(',') {
        let Some((key, value)) = pair.split_once(':') else {
            continue;
        };
        let key = key.trim().trim_matches('"').trim();
        let Ok(value) = value.trim().parse::<f32>() else {
            continue;
        };
        if !key.is_empty() && value.is_finite() {
            out.insert(key.to_owned(), value);
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A send holds its levels against a user preset: the file is loaded around them, and a
    /// level the file disagrees with does not cost the preset its name.
    #[test]
    fn a_locked_control_is_neither_loaded_nor_compared() {
        let g = crate::OutputGroup::default();
        let mut file = capture(&[&g]);
        file.insert("mix".into(), 0.9);
        file.insert("posthp".into(), 200.0);
        let recorder = crate::presets::Recorder::default();
        let locked = [g.mix.as_ptr()];

        apply(&file, &[&g], &[], &locked, &ParamSetter::new(&recorder));
        assert!(!recorder.wrote(g.mix.name()), "a locked control was loaded");
        assert!((g.post_highpass.unmodulated_plain_value() - 200.0).abs() < 0.5);
        assert!(still_applies(&file, &[&g], &locked));
        assert!(
            !still_applies(&file, &[&g], &[]),
            "the mix that differs went unseen"
        );
    }

    /// A name the player types cannot reach outside the folder it is saved in.
    ///
    /// The table is the point: each row is a way a string becomes a path somewhere else,
    /// and every one of them has been a real vulnerability in real software. A preset name
    /// is player input that becomes a file name, which is exactly the shape of that bug.
    #[test]
    fn a_preset_name_cannot_escape_the_folder_it_is_saved_in() {
        for hostile in [
            "../evil",
            "..\\evil",
            "/etc/passwd",
            "C:\\Windows\\system32\\x",
            "..",
            ".",
            "....",
            "a/../../b",
            "\0boom",
        ] {
            let got = safe_file_name(hostile);
            if let Some(name) = &got {
                assert!(
                    !name.contains('/') && !name.contains('\\') && !name.contains(".."),
                    "{hostile:?} survived as {name:?}, which still names somewhere else"
                );
                assert_ne!(name, ".", "{hostile:?} survived as the folder itself");
            }
        }
    }

    /// A name with nothing usable left in it is refused rather than saved as a hidden file.
    ///
    /// Without this, a name of nothing but punctuation reduces to the empty string and
    /// `"".json"` is a dotfile: saved, invisible in the picker, and impossible to delete
    /// from the panel that wrote it.
    #[test]
    fn a_name_with_nothing_left_in_it_is_refused() {
        for empty in ["", "   ", "...", "///", "\t\n", "!!!", "\u{a0}"] {
            assert_eq!(
                safe_file_name(empty),
                None,
                "{empty:?} reduced to nothing but was still accepted as a file name"
            );
        }
        // And a name too long to be one, which some filesystems refuse outright.
        assert_eq!(safe_file_name(&"a".repeat(65)), None);
        assert!(safe_file_name(&"a".repeat(64)).is_some());
    }

    /// Windows device names cannot be files, so a preset called `CON` would never save.
    #[test]
    fn a_name_windows_reserves_for_a_device_is_refused() {
        for reserved in ["CON", "con", "Com1", "LPT9", "nul"] {
            assert_eq!(
                safe_file_name(reserved),
                None,
                "{reserved:?} was accepted, and Windows will refuse to create it"
            );
        }
        // The rule is about the whole name, not about the letters appearing in one.
        assert!(safe_file_name("Console Verb").is_some());
    }

    /// A readable name stays readable, because the alternative is a folder of escapes.
    #[test]
    fn an_ordinary_name_survives_unchanged() {
        assert_eq!(safe_file_name("Big Hall 2"), Some("Big Hall 2".to_owned()));
        assert_eq!(
            safe_file_name("Matt's (wide) plate"),
            Some("Matt's (wide) plate".to_owned())
        );
        // Collapsed, so two names that look the same on screen are not two files.
        assert_eq!(
            safe_file_name("  Big   Hall  "),
            Some("Big Hall".to_owned())
        );
    }

    /// Values survive the trip to a file and back exactly.
    ///
    /// Exactly, not nearly: Rust writes the shortest text that reads back as the same
    /// number, and a preset that drifted a little every time it was saved would walk.
    #[test]
    fn every_value_reads_back_as_the_number_that_was_written() {
        let mut values = BTreeMap::new();
        for (i, v) in [
            0.0f32, 1.0, -36.0, 0.1, 1e-7, 19200.0, 2.6, 0.35123457, -0.000_123, 48_000.0,
        ]
        .iter()
        .enumerate()
        {
            values.insert(format!("p{i}"), *v);
        }

        let text = to_json("Round Trip", "reverb", &values);
        let back = from_json(&text).expect("the file did not read back at all");
        assert_eq!(back, values, "a value changed on the way through the file");
    }

    /// The file says what it is, so a reader can tell before trusting the numbers.
    #[test]
    fn the_file_carries_its_format_its_plugin_and_its_name() {
        let mut values = BTreeMap::new();
        values.insert("ldecay".to_owned(), 2.6);
        let text = to_json("Big Hall", "reverb", &values);

        assert!(text.contains("\"format\": 1"), "no format: {text}");
        assert!(text.contains("\"plugin\": \"reverb\""), "no plugin: {text}");
        assert!(text.contains("\"name\": \"Big Hall\""), "no name: {text}");
        assert!(text.contains("\"ldecay\": 2.6"), "no value: {text}");
    }

    /// A file that is not one of ours reads as absent rather than as half a preset.
    #[test]
    fn a_file_that_is_not_a_preset_reads_as_nothing() {
        for junk in [
            "",
            "{}",
            "not json at all",
            "{\"params\": {}}",
            "{\"params\": {\"a\": \"not a number\"}}",
            "{\"other\": {\"a\": 1.0}}",
        ] {
            assert_eq!(from_json(junk), None, "{junk:?} read as a preset");
        }
    }

    /// A value the file does not carry is read as missing, so the caller can default it.
    ///
    /// The half of the contract `apply` depends on: a preset written before a control
    /// existed has to give that control its default, and it can only do that if the
    /// absence survives being read.
    #[test]
    fn an_id_the_file_does_not_carry_is_absent_rather_than_zero() {
        let mut values = BTreeMap::new();
        values.insert("ldecay".to_owned(), 2.6);
        let back = from_json(&to_json("x", "reverb", &values)).unwrap();

        assert_eq!(back.get("ldecay"), Some(&2.6));
        assert_eq!(back.get("ldstdep"), None, "a missing id arrived as a value");
    }
}
