//! The player's own presets, as a row every panel can draw.
//!
//! One widget rather than eleven, because the factory picker already taught that lesson:
//! each front end grew its own and they drifted, one of them compared the patch against a
//! snapshot taken a frame too early and showed nothing at all for weeks. There is no
//! per-plugin behaviour here to justify a second copy, only a different set of parameters,
//! and that is an argument.
//!
//! The row is deliberately four controls and no dialogs. A dialog inside a plugin editor
//! has to be drawn, focused and dismissed by the editor itself, and a modal in a host
//! window is a thing players fight with; Delete asks by becoming a second button that says
//! what it will do, which is a confirmation that cannot be clicked through by accident.

use std::collections::BTreeMap;

use nice_plug::prelude::*;

use crate::userpresets::{self, Store};

/// Everything the row needs to remember between frames.
pub struct UserBank {
    store: Option<Store>,
    plugin: &'static str,
    /// The folder's contents as last read. Re-read after every change this row makes, and
    /// not every frame: listing a directory is a system call and this draws at frame rate.
    names: Vec<String>,
    /// The preset showing, and what it held when it was loaded.
    ///
    /// The values are kept so the name can clear itself when a knob moves, the same claim
    /// the factory picker makes. Comparing against the file rather than against a snapshot
    /// of the panel is what stops it clearing on the frame it was loaded, which is the bug
    /// the Reverb's picker had.
    showing: Option<(String, BTreeMap<String, f32>)>,
    /// What Save and Rename will use. Separate from the selection so that renaming is
    /// typing a new name and pressing Rename, rather than editing a label in place.
    typed: String,
    /// Delete has been clicked once and is asking.
    asking: bool,
    /// What went wrong, shown until the next thing the player does.
    trouble: Option<String>,
}

impl UserBank {
    /// `plugin` is the front end's own short name, and becomes the folder.
    pub(crate) fn new(plugin: &'static str) -> Self {
        let store = Store::for_plugin(plugin);
        let names = store.as_ref().map(Store::list).unwrap_or_default();
        Self {
            store,
            plugin,
            names,
            showing: None,
            typed: String::new(),
            asking: false,
            trouble: None,
        }
    }

    fn refresh(&mut self) {
        if let Some(store) = &self.store {
            self.names = store.list();
        }
    }
}

/// Save, load, rename and delete the player's own presets.
///
/// One button that opens a panel, rather than a row of controls. Drawn as a row it came to
/// four hundred points of header, which the Lab can afford and the Spring cannot: that
/// panel is five hundred wide in total, and the row made it thirteen hundred. A plugin's
/// window is sized to its controls here, so a header that does not fit the smallest panel
/// is a header that resizes it.
///
/// `groups` is every group the front end owns, held ones included. See
/// [`crate::userpresets`] for why a preset that skipped them would not be one.
pub(crate) fn user_bank_row(
    ui: &mut egui::Ui,
    bank: &mut UserBank,
    exposed: &[&dyn Params],
    held: &[&dyn Params],
    locked: &[ParamPtr],
    setter: &ParamSetter,
) {
    // Capture and comparison want every group; only `apply` cares which side a group is
    // on, because only `apply` writes.
    let groups: Vec<&dyn Params> = exposed.iter().chain(held.iter()).copied().collect();
    let groups = groups.as_slice();
    // The name goes as soon as the patch stops being that preset, so the button never
    // claims a sound it is not making. Compared against the file rather than against a
    // snapshot of the panel, which is what stops it clearing on the frame it was loaded.
    let stale = match &bank.showing {
        Some((_, saved)) => !userpresets::still_applies(saved, groups, locked),
        None => false,
    };
    if stale {
        bank.showing = None;
    }

    let writable = bank.store.is_some();
    let showing_name = bank.showing.as_ref().map(|(n, _)| n.clone());
    let label = match &showing_name {
        Some(name) => format!("User: {name}"),
        None => "User".to_owned(),
    };

    let button = ui.add_enabled(writable, egui::Button::new(label));
    let button = if writable {
        button.on_hover_text("Your own presets: save, load, rename, delete")
    } else {
        button.on_hover_text("No writable data folder was found for this account.")
    };
    if !writable {
        return;
    }

    let mut changed = false;
    // `CloseOnClickOutside`, or typing a name would dismiss the panel being typed into.
    egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(POPUP_WIDTH);

            if bank.names.is_empty() {
                ui.label(super::widgets::secondary(ui, "nothing saved yet"));
            }
            let mut picked: Option<String> = None;
            for name in &bank.names {
                let current = showing_name.as_deref() == Some(name.as_str());
                if ui.selectable_label(current, name).clicked() {
                    picked = Some(name.clone());
                }
            }
            if let Some(name) = picked {
                match bank.store.as_ref().and_then(|s| s.load(&name)) {
                    Some(values) => {
                        userpresets::apply(&values, exposed, held, locked, setter);
                        bank.typed = name.clone();
                        bank.showing = Some((name, values));
                        bank.trouble = None;
                    }
                    None => bank.trouble = Some(format!("could not read {name}")),
                }
                bank.asking = false;
            }

            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut bank.typed)
                    .hint_text("name")
                    .desired_width(POPUP_WIDTH),
            );

            let typed = bank.typed.trim().to_owned();
            let over = bank
                .store
                .as_ref()
                .is_some_and(|s| !typed.is_empty() && s.exists(&typed));

            ui.horizontal(|ui| {
                // Save writes whatever is on the panel under the typed name, replacing a
                // preset of that name if there is one. That replacement *is* the edit: a
                // preset is a set of values, so editing one is saving over it, and a
                // separate Edit button would do exactly this while implying something else.
                let save_label = if over { "Replace" } else { "Save" };
                if ui
                    .add_enabled(!typed.is_empty(), egui::Button::new(save_label))
                    .on_hover_text("Save the panel as it is now")
                    .clicked()
                {
                    let values = userpresets::capture(groups);
                    let saved = bank
                        .store
                        .as_ref()
                        .map(|s| s.save(&typed, bank.plugin, &values));
                    match saved {
                        Some(Ok(())) => {
                            bank.showing = Some((typed.clone(), values));
                            bank.trouble = None;
                        }
                        Some(Err(e)) => bank.trouble = Some(format!("could not save: {e}")),
                        None => {}
                    }
                    bank.asking = false;
                    changed = true;
                }

                // Rename needs something selected *and* a different name typed, which is
                // also the only state in which it does anything, so the button says so by
                // being dead.
                let rename_from = bank
                    .showing
                    .as_ref()
                    .filter(|(n, _)| !typed.is_empty() && *n != typed)
                    .cloned();
                if ui
                    .add_enabled(rename_from.is_some(), egui::Button::new("Rename"))
                    .on_hover_text("Rename the selected preset to the typed name")
                    .clicked()
                {
                    if let Some((from, values)) = rename_from {
                        let done = bank.store.as_ref().map(|s| s.rename(&from, &typed));
                        match done {
                            Some(Ok(())) => {
                                bank.showing = Some((typed.clone(), values));
                                bank.trouble = None;
                            }
                            Some(Err(e)) => bank.trouble = Some(format!("could not rename: {e}")),
                            None => {}
                        }
                    }
                    bank.asking = false;
                    changed = true;
                }

                // Two clicks, and the second one says what it will do. Deleting is the one
                // action here that cannot be undone from this panel: the file is gone and
                // nothing here can put it back, so it is worth the extra click.
                let selected = bank.showing.as_ref().map(|(n, _)| n.clone());
                if bank.asking {
                    if ui
                        .add_enabled(selected.is_some(), egui::Button::new("Delete?"))
                        .on_hover_text("Click again to delete this preset from disk")
                        .clicked()
                    {
                        if let Some(name) = selected {
                            let done = bank.store.as_ref().map(|s| s.delete(&name));
                            match done {
                                Some(Ok(())) => {
                                    bank.showing = None;
                                    bank.trouble = None;
                                }
                                Some(Err(e)) => {
                                    bank.trouble = Some(format!("could not delete: {e}"))
                                }
                                None => {}
                            }
                        }
                        bank.asking = false;
                        changed = true;
                    }
                } else if ui
                    .add_enabled(selected.is_some(), egui::Button::new("Delete"))
                    .clicked()
                {
                    bank.asking = true;
                }
            });

            if let Some(trouble) = bank.trouble.clone() {
                ui.label(super::widgets::secondary(ui, &trouble));
            }
        });

    if changed {
        bank.refresh();
    }
}

/// Wide enough for a name the player would actually type. The button that opens this is
/// one word, so this width costs the header nothing.
const POPUP_WIDTH: f32 = 190.0;

impl UserBank {
    /// A bank with nowhere to write, for drawing the button without touching a disk.
    ///
    /// The headless renderer and the layout tests draw every panel, and a panel that
    /// created a folder in the player's account as a side effect of being measured would
    /// be a surprising thing for `cargo test` to do.
    pub(crate) fn detached() -> Self {
        Self {
            store: None,
            plugin: "detached",
            names: Vec::new(),
            showing: None,
            typed: String::new(),
            asking: false,
            trouble: None,
        }
    }
}
