//! Every string a panel can put on screen, gathered rather than listed.

use nice_plug::prelude::Params;

use crate::LabParams;

include!(concat!(env!("OUT_DIR"), "/panel_sources.rs"));

/// Every name, help string and formatted value a parameter set can put on screen.
pub(super) fn param_text(params: &impl Params) -> Vec<String> {
    let mut out = Vec::new();
    for (_, ptr, _) in params.param_map() {
        // Safe: `params` outlives this function, which is the whole requirement.
        let name = unsafe { ptr.name() };
        out.push(name.to_string());
        if let Some(text) = crate::help::help(name) {
            out.push(text.to_string());
        }
        // Both ends of the range and the middle, since a formatter can introduce
        // characters the label never had: a unit, a sign, an exponent.
        for normalized in [0.0, 0.5, 1.0] {
            out.push(unsafe { ptr.normalized_value_to_string(normalized, true) });
        }
    }
    out
}

/// Every `"..."` literal in the panel sources under `served`.
///
/// `build.rs` gathers the sources, so adding a file to a panel adds it here. Naming them
/// was the alternative and it is the one that rots: a sibling left off the list is silently
/// unscanned, and the test that reads this goes on passing while proving less.
pub(super) fn literals_under(served: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (_, source) in sources_under(served) {
        out.extend(literals(source));
    }
    out
}

/// Every gathered source served under `served`, as path and contents.
///
/// What [`literals_under`] reads, and what a test asking whether a file *does* something
/// reads: a front end that has to call the same pair of lines as its twelve siblings is
/// checkable here and nowhere else, since nothing enumerates a `process` at run time.
///
/// Asserts that the prefix matched something, because an empty harvest is exactly the
/// failure being guarded against and it reads as a pass everywhere else.
pub(super) fn sources_under(served: &str) -> Vec<(&'static str, &'static str)> {
    let found: Vec<_> = SOURCES
        .iter()
        .filter(|(path, _)| path.starts_with(served))
        .copied()
        .collect();
    assert!(
        !found.is_empty(),
        "no panel source is served under {served:?}, so nothing was harvested: a folder \
         was renamed and `build.rs` no longer reaches it"
    );
    found
}

/// Every `"..."` literal in a source file.
fn literals(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = source.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut text = String::new();
        let mut escaped = false;
        for (_, c) in chars.by_ref() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '\\' => escaped = true,
                '"' => break,
                _ => text.push(c),
            }
        }
        out.push(text);
    }
    out
}

/// Every string the editor can draw, gathered from the places it draws them from.
///
/// Assembled rather than listed, because a hand-written list of labels is a list that
/// rots: it would be correct on the day it was written and silently incomplete after the
/// next control was added. The literals come out of the editor's own source, which is the
/// same trick the column-count test uses: nothing enumerates the labels at run time, so
/// the source is the only honest enumeration.
pub fn drawable_text(params: &LabParams) -> Vec<String> {
    let mut out = vec![
        // Not reachable from the parameters or the source scan: the window title is
        // passed to `ResizableWindow`, and the value column renders whatever a
        // parameter's formatter produces.
        crate::TITLE.to_string(),
    ];

    out.extend(param_text(params));

    for preset in crate::front::lab::presets::offered() {
        out.push(preset.name().to_string());
        out.push(preset.note().to_string());
    }

    // Section headings, row labels and the notes paragraph, taken from the layout's own
    // source. Any `"..."` literal in it is something that can reach a label.
    out.extend(literals_under("editor/"));

    out
}
