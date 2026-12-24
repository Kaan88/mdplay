//! The Look dialog's open preset list and one-step Undo. The profile stores only the
//! effective look and its preset reference. Native file choosers run through queued actions.

use super::*;
use crate::look::{self, Look, presets};
use mdshared_ui::menu::{ChipTone, Item};
use mdshared_ui::settings::Slot;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct PresetDialog {
    folder: Option<PathBuf>,
    files: Vec<String>,
    available: bool,
    label: String,
    undo: Option<Look>,
}

impl PresetDialog {
    fn refresh(&mut self, look: &Look) {
        self.files = self
            .folder
            .as_deref()
            .map(presets::list)
            .unwrap_or_default();
        self.available = look.preset.available();
    }
}

impl App {
    pub(super) fn open_look_presets(&mut self) {
        let mut presets = Box::new(PresetDialog {
            folder: presets::folder(),
            ..PresetDialog::default()
        });
        presets.refresh(&self.look);
        self.look_presets = Some(presets);
        self.refresh_preset_label();
    }

    fn refresh_preset_label(&mut self) {
        if let (Some(dialog), Some(form)) = (&mut self.look_presets, &mut self.look_form) {
            let label = self.look.preset_label(dialog.available);
            if label != dialog.label {
                form.set_reported_dropdown_label(look::ID_PRESET, &label);
                dialog.label = label;
            }
        }
    }

    fn update_look_footer(&mut self) {
        if let (Some(dialog), Some(form)) = (&self.look_presets, &mut self.look_form) {
            let label = if dialog.undo.is_some() {
                "Undo"
            } else {
                "Reset to defaults"
            };
            form.set_footer_action(Some((look::ID_LOOK_RESET, label.into())));
        }
    }

    pub(super) fn clear_look_undo(&mut self) {
        if let Some(dialog) = &mut self.look_presets
            && dialog.undo.take().is_some()
        {
            self.update_look_footer();
            self.dirty = true;
        }
    }

    pub(super) fn save_look_edit(&mut self) {
        self.clear_look_undo();
        host::look_set(&self.look.to_text());
        self.refresh_preset_label();
    }

    fn open_preset_menu(&mut self) {
        let (Some(dialog), Some(form)) = (&mut self.look_presets, &mut self.look_form) else {
            return;
        };
        dialog.refresh(&self.look);
        let label = self.look.preset_label(dialog.available);
        // The geometry is unchanged by the selected label, so the current button can anchor
        // the menu before the next paint.
        if label != dialog.label {
            form.set_reported_dropdown_label(look::ID_PRESET, &label);
            dialog.label = label;
        }
        let reference = &self.look.preset;
        let mut selected = None;
        let mut items: Vec<_> = presets::BUILT_INS
            .iter()
            .enumerate()
            .map(|(id, name)| {
                let checked =
                    dialog.available && reference.file.is_none() && reference.name == *name;
                if checked {
                    selected = Some(id);
                }
                Item::new(id, *name).checked(checked)
            })
            .collect();
        for (index, name) in dialog.files.iter().enumerate() {
            let id = items.len();
            let checked = dialog.available
                && dialog
                    .folder
                    .as_ref()
                    .is_some_and(|folder| reference.file.as_ref() == Some(&folder.join(name)));
            if checked {
                selected = Some(id);
            }
            let item = Item::new(id, presets::name(Path::new(name))).checked(checked);
            items.push(if index == 0 { item.sep() } else { item });
        }
        items.push(Item::new(items.len(), "Browse for a file…").sep());
        items.push(Item::new(items.len(), "Open presets folder"));
        form.open_reported_menu(look::ID_PRESET, items, selected);
    }

    pub(super) fn preset_action(&mut self) {
        let press = self
            .look_form
            .as_mut()
            .and_then(|form| form.take_control_press());
        let Some(press) = press else { return };
        match (press.slot, press.item) {
            (Slot::Button, _) => self.pending.push(Action::LookFile(true)),
            (Slot::More, None) => self.open_preset_menu(),
            (Slot::More, Some(id)) => self.choose_preset(id),
            _ => {}
        }
        self.dirty = true;
    }

    fn choose_preset(&mut self, id: usize) {
        if let Some(next) = presets::built_in(id, &self.look) {
            self.replace_look(next, true);
            return;
        }
        let Some(dialog) = &self.look_presets else {
            return;
        };
        let index = id - presets::BUILT_INS.len();
        if let Some(path) = dialog
            .files
            .get(index)
            .zip(dialog.folder.as_ref())
            .map(|(file, folder)| folder.join(file))
        {
            self.open_look_path(&path);
        } else if index == dialog.files.len() {
            self.pending.push(Action::LookFile(false));
        } else if index == dialog.files.len() + 1 {
            self.pending.push(Action::LookPresetsFolder);
        }
    }

    pub(super) fn reset_or_undo_look(&mut self) {
        let Some(dialog) = &mut self.look_presets else {
            return;
        };
        if let Some(prior) = dialog.undo.take() {
            self.replace_look(prior, false);
        } else if let Some(next) = presets::built_in(0, &self.look) {
            self.replace_look(next, true);
        }
    }

    pub fn open_look_path(&mut self, path: &Path) {
        if let Some(mut next) =
            Look::read_file(path).and_then(|text| Look::preset_from_text(&text, &self.look))
        {
            next.remember_preset(presets::name(path), Some(path.to_owned()));
            self.replace_look(next, true);
        } else {
            let file = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            self.preset_error(format!("{file} is not a look file"));
        }
    }

    pub fn preset_error(&mut self, message: String) {
        host::log(&message);
        if let Some(form) = &mut self.look_form {
            form.set_status(look::ID_PRESET, Some((message, ChipTone::Error)));
            self.dirty = true;
        }
    }

    pub fn look_dialog_open(&self) -> bool {
        self.look_form.is_some()
    }

    pub fn look_presets_folder(&self) -> Option<PathBuf> {
        self.look_presets.as_ref()?.folder.clone()
    }

    pub fn save_look_path(&mut self, path: &Path) {
        let text = self.look.preset_text();
        if text.len() > look::MAX_TEXT {
            self.preset_error("The preset exceeds the 16 KiB file limit.".into());
            return;
        }
        if mdshared_app::files::replace(path, text.as_bytes()).is_err() {
            let file = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            self.preset_error(format!("Could not save {file}"));
            return;
        }
        self.look
            .remember_preset(presets::name(path), Some(path.to_owned()));
        if let Some(dialog) = &mut self.look_presets {
            dialog.available = true;
        }
        if let Some(form) = &mut self.look_form {
            form.set_status(look::ID_PRESET, None);
        }
        self.save_look_edit();
        self.dirty = true;
    }

    #[cfg(test)]
    pub fn open_look_file(&mut self, text: &str) -> bool {
        let Some(next) = Look::preset_from_text(text, &self.look) else {
            return false;
        };
        self.replace_look(next, true);
        true
    }

    fn replace_look(&mut self, next: Look, undoable: bool) {
        let prior = std::mem::replace(&mut self.look, next);
        let art_changed =
            prior.art_follows != self.look.art_follows || prior.art_kind != self.look.art_kind;
        let title_changed = prior.window.title_script() != self.look.window.title_script()
            || prior.window.tray_script() != self.look.window.tray_script();
        if let Some(dialog) = &mut self.look_presets {
            if undoable {
                dialog.undo = Some(prior);
            }
            dialog.available = self.look.preset.available();
        }
        host::look_set(&self.look.to_text());
        self.apply_look();
        self.status_settings_changed();
        if title_changed {
            self.read_title(host::pb_state().playing);
        }
        if art_changed {
            self.refresh_look_art();
        }
        self.look_close_text_menu();
        self.look_held = false;
        if let Some(form) = &mut self.look_form {
            let draft = form.value(look::ID_TOKEN);
            form.set_rows(look::form_rows(&self.look));
            if let Some(value) = draft {
                form.set_value(look::ID_TOKEN, value);
            }
            look::update_glass_rows(form, &self.look);
            for id in [
                look::ID_PRESET,
                look::ID_VIS_LOW,
                look::ID_VIS_HIGH,
                look::ID_VIS_FLOOR,
                look::ID_VIS_CEILING,
                look::ID_VIS_SPEC_FLOOR,
                look::ID_VIS_SPEC_CEILING,
            ] {
                form.set_status(id, None);
            }
        }
        self.update_look_footer();
        self.refresh_preset_label();
        self.dirty = true;
    }
}

#[cfg(test)]
mod preset_tests {
    use super::*;
    use crate::host::fake;
    use mdshared_ui::settings::{Outcome, Value};

    struct Profile(PathBuf);

    impl Profile {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("mdplay-look-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            fake::reset();
            fake::with(|h| h.profile_path = path.to_string_lossy().into_owned());
            Self(path)
        }

        fn looks(&self) -> PathBuf {
            self.0.join("mdplay").join("looks")
        }

        fn file(&self, name: &str, text: &str) -> PathBuf {
            let folder = self.looks();
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join(name);
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Profile {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn conditional_rows_follow_accent_and_glass_changes_in_the_same_open_form() {
        fake::reset();
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        let change = |app: &mut App, id, index| {
            app.look_outcome(Outcome::Changed {
                id,
                value: Value::Choice(index),
            });
            app.paint();
        };
        assert!(
            app.look_form
                .as_ref()
                .unwrap()
                .value(look::ID_CUSTOM)
                .is_none()
        );
        change(&mut app, look::ID_ACCENT, 3);
        assert!(app.look_form.as_mut().unwrap().focus_row(look::ID_CUSTOM));
        change(&mut app, look::ID_ACCENT, 2);
        assert!(
            app.look_form
                .as_ref()
                .unwrap()
                .value(look::ID_CUSTOM)
                .is_none()
        );

        app.select_look_page(1);
        app.paint();
        assert!(app.look_form.as_mut().unwrap().focus_row(look::ID_REACH));
        assert!(
            !app.look_form
                .as_mut()
                .unwrap()
                .focus_row(look::ID_PANE_FROST)
        );
        change(&mut app, look::ID_REACH, 2);
        assert!(
            app.look_form
                .as_mut()
                .unwrap()
                .focus_row(look::ID_PANE_FROST)
        );
        assert!(
            app.look_form
                .as_mut()
                .unwrap()
                .focus_row(look::ID_PLAYLIST_FROST)
        );
        change(&mut app, look::ID_BACKDROP, 0);
        for id in [look::ID_REACH, look::ID_PANE_FROST, look::ID_PLAYLIST_FROST] {
            assert!(!app.look_form.as_mut().unwrap().focus_row(id));
        }
    }

    #[test]
    fn the_list_is_bounded_and_refreshes_only_on_open() {
        let profile = Profile::new("list");
        let mut app = App::new(1.0, 1100, 700);
        assert!(app.look_presets.is_none());
        assert!(!profile.looks().exists());
        for index in 0..presets::MAX_FILES + 3 {
            profile.file(&format!("Paper{index:02}.MDLOOK"), "cannot parse this");
        }
        profile.file(
            "Ignore.txt",
            "mdplay-look 1
",
        );
        std::fs::create_dir(profile.looks().join("Ignore.mdlook")).unwrap();
        app.open_look();
        app.paint();
        let files = &app.look_presets.as_ref().unwrap().files;
        assert_eq!(files.len(), presets::MAX_FILES);
        assert_eq!(files.first().unwrap(), "Paper00.MDLOOK");
        profile.file(
            "Earlier.mdlook",
            "mdplay-look 1
scheme light
",
        );
        app.paint();
        assert_eq!(
            app.look_presets.as_ref().unwrap().files[0],
            "Paper00.MDLOOK"
        );
        app.open_preset_menu();
        assert_eq!(
            app.look_presets.as_ref().unwrap().files[0],
            "Earlier.mdlook"
        );
        app.choose_preset(presets::BUILT_INS.len());
        assert_eq!(app.look.preset.name, "Earlier");
        assert_eq!(app.look.base.scheme, mdshared_ui::appearance::Scheme::Light);
    }

    #[test]
    fn solid_has_neither_glass_nor_animation() {
        let solid = presets::built_in(4, &Look::default()).unwrap();
        assert_eq!(solid.preset_label(true), "Solid");
        assert_eq!(solid.backdrop, mdshared_app::backdrop::Backdrop::Off);
        assert_eq!(solid.base.motion, mdshared_ui::appearance::Speed::Off);
    }

    #[test]
    fn choosing_a_builtin_applies_it_and_undo_restores_the_previous_look() {
        let _profile = Profile::new("builtin");
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        let prior = app.look.clone();
        app.choose_preset(4);
        assert_eq!(app.look.preset_label(true), "Solid");
        assert_eq!(app.look.backdrop, mdshared_app::backdrop::Backdrop::Off);
        assert_eq!(app.look.base.motion, mdshared_ui::appearance::Speed::Off);
        assert_eq!(Look::parse(&host::look_get()), app.look);
        app.reset_or_undo_look();
        assert_eq!(app.look, prior);
        assert_eq!(Look::parse(&host::look_get()), prior);
        app.choose_preset(2);
        app.look_outcome(Outcome::Closed);
        app.open_look();
        assert!(app.look_presets.as_ref().unwrap().undo.is_none());
    }

    #[test]
    fn a_row_edit_disarms_preset_undo() {
        let _profile = Profile::new("undo-edit");
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        app.choose_preset(1);
        assert!(app.look_presets.as_ref().unwrap().undo.is_some());
        app.look_outcome(Outcome::Changed {
            id: look::ID_TRAY_ICON,
            value: Value::Choice(1),
        });
        assert!(app.look_presets.as_ref().unwrap().undo.is_none());
        let edited = app.look.window.tray;
        assert_ne!(edited, Look::default().window.tray);
        app.reset_or_undo_look();
        assert_eq!(app.look.preset_label(true), "Default");
        assert_eq!(app.look.window.tray, edited);
    }

    #[test]
    fn saving_disarms_reset_undo_and_selects_the_saved_file() {
        let profile = Profile::new("undo-save");
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        app.reset_or_undo_look();
        assert!(app.look_presets.as_ref().unwrap().undo.is_some());
        let path = profile.looks().join("My look.mdlook");
        app.save_look_path(&path);
        assert!(app.look_presets.as_ref().unwrap().undo.is_some());
        std::fs::create_dir_all(profile.looks()).unwrap();
        app.save_look_path(&path);
        assert!(app.look_presets.as_ref().unwrap().undo.is_none());
        assert_eq!(app.look.preset_label(true), "My look");
    }

    #[test]
    fn saving_a_preset_above_the_old_limit_keeps_the_whole_file() {
        let profile = Profile::new("large");
        let path = profile.file("Roomy.mdlook", "old");
        let mut app = App::new(1., 1100, 700);
        app.open_look();
        let script = "%25".repeat(512);
        app.look = Look::parse(&format!(
            "mdplay-look 1\nstatus-format {script}\ntitle-format {script}\ntray-format {script}\n"
        ));
        let expected = app.look.preset_text();
        assert!(expected.len() > 4096);
        app.save_look_path(&path);
        assert_eq!(Look::read_file(&path).as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn a_bad_file_keeps_the_look_and_reports_the_same_error_to_the_console() {
        let profile = Profile::new("bad");
        let path = profile.file("Broken.mdlook", "broken");
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        let before = app.look.clone();
        app.paint();
        let row = |a: &App, i| a.look_form.as_ref().unwrap().rect_of_row(i).y;
        let normal = row(&app, 2);
        app.open_look_path(&path);
        app.paint();
        assert!(row(&app, 2) > normal, "the error takes space below Preset");
        assert_eq!(app.look, before);
        assert!(app.look_presets.as_ref().unwrap().undo.is_none());
        assert!(fake::with(|h| h
            .calls
            .iter()
            .any(|line| line == "log Broken.mdlook is not a look file")));
    }

    #[test]
    fn a_deleted_remembered_file_becomes_custom_and_a_pane_menu_edit_marks_it_modified() {
        let profile = Profile::new("modified");
        let path = profile.file(
            "Paper.mdlook",
            "mdplay-look 1
scheme light
",
        );
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        app.open_look_path(&path);
        assert_eq!(app.look_presets.as_ref().unwrap().label, "Paper");
        app.look_outcome(Outcome::Closed);
        app.vis_command(crate::ui::vismenu::BASE + 1);
        let saved = Look::parse(&host::look_get());
        assert_eq!(saved.preset_label(true), "Paper (modified)");
        app.open_look();
        assert_eq!(app.look_presets.as_ref().unwrap().label, "Paper (modified)");
        std::fs::remove_file(path).unwrap();
        app.paint();
        assert_eq!(app.look_presets.as_ref().unwrap().label, "Paper (modified)");
        app.open_preset_menu();
        assert_eq!(app.look_presets.as_ref().unwrap().label, "Custom");
    }

    #[test]
    fn reset_replaces_all_appearance_and_keeps_behaviour_and_layout() {
        let _profile = Profile::new("reset");
        fake::with(|h| {
            h.look = "mdplay-look 1
scheme cool
art-column off
art-pane selection
            depth cards
            toolbar none
vis-mode spectrogram
            vis-hz 50 12000
window-close close-hides
            tray-icon always
status-format Status
title-format Title
tray-format Tip
            hosted-controls off
"
            .into()
        });
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        app.select_look_page(3);
        let old = app.look.clone();
        assert_ne!(old.toolbar, Look::default().toolbar);
        assert_ne!(old.vis, Look::default().vis);
        assert_ne!(old.art_column, Look::default().art_column);
        let layout = app.lay.clone();
        let reset = |app: &mut App| {
            app.paint();
            let r = app.look_form.as_ref().unwrap().footer_action_rect();
            app.look_press(r.cx(), r.cy(), Mods::NONE, 1);
            app.look_release(r.cx(), r.cy());
        };
        reset(&mut app);
        let mut expected = Look::parse(
            "mdplay-look 1\nwindow-close close-hides\ntray-icon always\nstatus-format Status\n\
             title-format Title\ntray-format Tip\nhosted-controls off\n",
        );
        expected.remember_preset("Default".into(), None);
        assert_eq!(app.look, expected);
        assert_eq!(app.lay.to_text(), layout.to_text());
        assert_eq!(app.look_form.as_ref().unwrap().current_category(), 3);
        reset(&mut app);
        assert_eq!(app.look, old);
        assert_eq!(app.lay.to_text(), layout.to_text());
    }

    #[test]
    fn a_file_can_explicitly_reset_behaviour_and_save_writes_every_behaviour_key() {
        let profile = Profile::new("save");
        let mut app = App::new(1.0, 1100, 700);
        app.open_look();
        let original = app.look.clone();
        let folder = profile.looks();
        std::fs::create_dir_all(&folder).unwrap();
        let saved = folder.join("All settings.mdlook");
        app.save_look_path(&saved);
        let text = std::fs::read_to_string(&saved).unwrap();
        assert_eq!(app.look.preset_label(true), "All settings");
        assert!(text.len() <= look::MAX_TEXT);
        assert!(!text.contains(
            "
preset"
        ));
        for key in [
            "window-close",
            "tray-icon",
            "status-format",
            "title-format",
            "tray-format",
            "hosted-controls",
        ] {
            assert!(
                text.lines()
                    .any(|line| line == key || line.starts_with(&format!("{key} "))),
                "{key}"
            );
        }
        let changed = Look::parse(
            "mdplay-look 1
window-close close-hides
tray-icon always
            status-format Updated
title-format Title
tray-format Tip
hosted-controls off
",
        );
        assert_eq!(Look::preset_from_text(&text, &changed).unwrap(), original);
    }

    #[test]
    fn an_appearance_only_preset_keeps_each_omitted_behaviour_key() {
        let changed = Look::parse(
            "mdplay-look 1\nwindow-close close-hides\ntray-icon always\n\
            status-format Updated\ntitle-format Title\ntray-format Tip\nhosted-controls off\n",
        );
        let partial = Look::preset_from_text(
            "mdplay-look 1
scheme light
",
            &changed,
        )
        .unwrap();
        assert_eq!(partial.window, changed.window);
        assert_eq!(partial.status.script(), changed.status.script());
        assert!(!partial.hosted_panel_style);
    }
}
