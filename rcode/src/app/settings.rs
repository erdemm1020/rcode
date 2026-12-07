//! Changing settings, and applying a configuration while running.
use super::App;
use crate::config::Config;
use crate::keymap::{Keymap, config_name};
use crate::settings::{SETTINGS, set_value};
use crate::theme::{BUILTIN, Theme};
use crate::workspace::identity;
use ratatui::crossterm::event::KeyEvent;
use std::path::PathBuf;

/// `(section, key, TOML value)`; `None` removes the key.
type Write = (&'static str, String, Option<String>);

impl App {
    fn config_file(&self) -> Option<PathBuf> {
        self.folder.as_ref().map(|f| f.join("config.toml"))
    }

    pub(super) fn themes(&self) -> Vec<String> {
        let folder = self.folder.as_ref().map(|f| f.join("themes"));
        let files = folder.and_then(|f| std::fs::read_dir(f).ok());
        let mut names: Vec<String> = files
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()))
            .filter(|n| !BUILTIN.iter().any(|b| b.0 == n))
            .collect();
        names.sort();
        names
    }

    /// Moves a setting to its next or previous value, applies and saves it.
    pub(super) fn change_setting(&mut self, index: usize, delta: i64) {
        let themes = self.themes();
        let Some(setting) = SETTINGS.get(index) else { return };
        let mut config = self.config.clone();
        let value = setting.change(&mut config, delta, &themes);
        self.apply_config(config);
        self.persist(&[(setting.section, setting.key.to_string(), Some(value))]);
    }

    /// Back to the value the editor starts with: the file stops saying otherwise.
    pub(super) fn reset_setting(&mut self, index: usize) {
        let Some(setting) = SETTINGS.get(index) else { return };
        let mut config = self.config.clone();
        setting.reset(&mut config);
        if config == self.config {
            return;
        }
        self.apply_config(config);
        self.persist(&[(setting.section, setting.key.to_string(), None)]);
    }

    pub(super) fn themes_folder(&self) -> Option<PathBuf> {
        self.folder.as_ref().map(|f| f.join("themes"))
    }

    /// Uses a theme, now and from now on.
    pub(super) fn set_theme(&mut self, name: &str) {
        let mut config = self.config.clone();
        config.ui.theme = name.to_string();
        let value = format!("\"{name}\"");
        self.apply_config(config);
        self.persist(&[("ui", "theme".into(), Some(value))]);
    }

    /// Back to the default keys of a command.
    pub(super) fn reset_binding(&mut self, name: &str) {
        let defaults = Keymap::new(&Config::default()).0.keys_of(name);
        let mut config = self.config.clone();
        let removed: Vec<String> = config
            .keys
            .iter()
            .filter(|(key, action)| *action == name || *action == "none" && defaults.contains(key))
            .map(|(key, _)| key.clone())
            .collect();
        if removed.is_empty() {
            return;
        }
        removed.iter().for_each(|key| {
            config.keys.remove(key);
        });
        self.apply_config(config);
        let writes: Vec<Write> = removed.into_iter().map(|key| ("keys", key, None)).collect();
        self.persist(&writes);
    }

    /// Gives a command the key just pressed.
    pub(super) fn bind_key(&mut self, name: &str, event: KeyEvent) {
        let Some(key) = config_name(event) else {
            return self.notify("Touche réservée à la saisie : ajoutez Ctrl, Alt ou Cmd");
        };
        let mut config = self.config.clone();
        let mut writes: Vec<Write> = Vec::new();
        // The command leaves its former keys.
        for old in self.keymap.keys_of(name) {
            config.keys.insert(old.clone(), "none".into());
            writes.push(("keys", old, Some("\"none\"".into())));
        }
        config.keys.insert(key.clone(), name.to_string());
        writes.push(("keys", key, Some(format!("\"{name}\""))));
        self.apply_config(config);
        self.persist(&writes);
    }

    /// Writes changes to the configuration file, unless it cannot be read.
    fn persist(&mut self, writes: &[Write]) {
        let Some(file) = self.config_file() else {
            return self.notify("Pas de fichier de configuration : réglage pour cette session");
        };
        let mut text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return self.notify(&format!("Réglage non enregistré : {e}")),
        };
        if Config::parse(&text).is_err() {
            return self.notify("Fichier de configuration invalide : non modifié, corrigez-le");
        }
        for (section, key, value) in writes {
            text = set_value(&text, section, key, value.as_deref());
        }
        if let Err(e) = Config::parse(&text) {
            return self.notify(&format!("Réglage non enregistré : {e}"));
        }
        // Written whole, then renamed over the old file.
        let result = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
            let temporary = file.with_extension("toml.tmp");
            std::fs::write(&temporary, text)?;
            std::fs::rename(&temporary, &file)
        });
        if let Err(e) = result {
            self.notify(&format!("Réglage non enregistré : {e}"));
        }
        // An open tab of the file follows.
        self.tick();
    }

    /// Opens the configuration file, starting it from the commented example.
    pub(super) fn open_config(&mut self) {
        let Some(file) = self.config_file() else {
            return self.notify("Pas de dossier de configuration");
        };
        if !file.exists() {
            let created = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, include_str!("../../config.example.toml")));
            if let Err(e) = created {
                return self.notify(&format!("Impossible de créer la configuration : {e}"));
            }
        }
        self.open_path(&file);
    }

    /// Reads the configuration again after its file was saved.
    pub(super) fn reload_config(&mut self, saved: &std::path::Path) {
        let Some(file) = self.config_file() else { return };
        if identity(saved) != identity(&file) {
            return;
        }
        match Config::load(&file) {
            (config, None) => {
                self.apply_config(config);
                self.notify("Réglages appliqués");
            }
            (_, Some(e)) => self.notify(&e),
        }
    }

    pub(super) fn toggle_vim(&mut self) {
        let mut config = self.config.clone();
        let vim = config.editor.controls != "vim";
        config.editor.controls = if vim { "vim" } else { "classic" }.into();
        let value = format!("\"{}\"", config.editor.controls);
        self.apply_config(config);
        self.persist(&[("editor", "controls".into(), Some(value))]);
    }

    /// Makes a configuration the current one, everywhere it matters.
    fn apply_config(&mut self, config: Config) {
        let old = std::mem::replace(&mut self.config, config);
        let new = self.config.clone();
        let (mut keymap, errors) = Keymap::new(&new);
        keymap.show_command(self.keymap.shows_command());
        self.keymap = keymap;
        errors.iter().for_each(|e| self.notify(e));
        self.set_controls();
        if new.ui.theme != old.ui.theme {
            let themes = self.folder.as_ref().map(|f| f.join("themes"));
            let (theme, error) = Theme::load(&new.ui.theme, themes.as_deref());
            self.theme = theme;
            error.iter().for_each(|e| self.notify(e));
        }
        if new.editor.word_wrap != old.editor.word_wrap {
            self.set_wrap(new.editor.word_wrap);
        }
        if !new.editor.preview_tabs {
            self.workspace.keep_all_tabs();
        }
        if new.editor != old.editor {
            self.workspace.set_indent(new.editor.tab_width, new.editor.insert_spaces);
            self.apply_habits();
        }
        if new.explorer.width != old.explorer.width {
            self.explorer_width = new.explorer.width;
        }
        if new.terminal.height != old.terminal.height {
            self.terminal_height = new.terminal.height;
        }
        if new.explorer.show_hidden != old.explorer.show_hidden
            && let Some(tree) = self.tree.as_mut()
        {
            tree.set_hidden(new.explorer.show_hidden);
        }
        if new.lsp != old.lsp {
            self.close_completion();
            if new.lsp.enabled != old.lsp.enabled {
                self.code.manager.restart();
                self.code.requests.clear();
            }
        }
        if new.ai != old.ai {
            self.dismiss_suggestion();
            self.forget_suggestions();
        }
        if new.git != old.git {
            self.git.clear();
            self.refresh_git();
        }
        if new.images != old.images {
            self.forget_pictures();
        }
        self.view.follow = true;
        self.sync_documents();
    }
}
