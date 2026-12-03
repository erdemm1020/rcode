//! The settings window: categories, their rows, keys and clicks.
use super::{App, Field};
use crate::action::Action;
use crate::settings::{CATEGORIES, SETTINGS};
use crate::text::Motion;
use crate::workspace::palette::{commands, rank};
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

/// Rows moved by a page key.
const PAGE: usize = 10;

#[derive(Default)]
pub struct SettingsWindow {
    /// Index in `CATEGORIES`.
    pub category: usize,
    /// Selected row of those shown.
    pub row: usize,
    /// First visible row.
    pub top: usize,
    /// While searching, rows come from every category.
    pub searching: bool,
    pub query: Field,
    /// Name of the action waiting for its new key.
    pub capture: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Control {
    Switch(bool),
    /// Values reached one step at a time.
    Stepper,
    /// A shortcut.
    Key,
}

#[derive(Clone, Copy)]
enum Target {
    /// Index in `SETTINGS`.
    Setting(usize),
    /// The shortcut of the action with this name.
    Binding(&'static str),
}

pub struct SettingRow {
    pub label: String,
    pub value: String,
    pub help: String,
    pub control: Control,
    /// Differs from what the editor starts with.
    pub changed: bool,
    target: Target,
}

impl SettingRow {
    /// The value as drawn, with its handles.
    pub fn display(&self) -> String {
        match self.control {
            Control::Switch(true) => "● oui".into(),
            Control::Switch(false) => "○ non".into(),
            Control::Stepper => format!("‹ {} ›", self.value),
            Control::Key if self.value.is_empty() => "—".into(),
            Control::Key => self.value.clone(),
        }
    }
}

/// Where the window was drawn.
#[derive(Default, Clone, Copy)]
pub struct SettingsAreas {
    pub frame: Rect,
    pub close: Rect,
    /// The rows inside the two boxes.
    pub categories: Rect,
    pub list: Rect,
}

/// First category shown in `height` rows.
pub fn first_category(selected: usize, height: u16) -> usize {
    (selected + 1).saturating_sub(usize::from(height.max(1)))
}

impl App {
    pub fn settings(&self) -> Option<&SettingsWindow> {
        self.settings.as_ref()
    }

    fn setting_row(&self, index: usize) -> SettingRow {
        let setting = &SETTINGS[index];
        let value = setting.shown(&self.config);
        let control = match setting.switched_on(&self.config) {
            Some(on) => Control::Switch(on),
            None => Control::Stepper,
        };
        let changed = value != setting.shown(&Default::default());
        SettingRow {
            label: setting.label.into(),
            value,
            help: setting.help.into(),
            control,
            changed,
            target: Target::Setting(index),
        }
    }

    fn binding_rows(&self) -> impl Iterator<Item = SettingRow> {
        commands().into_iter().map(|c| {
            let changed = self.config.keys.values().any(|action| action == c.name);
            SettingRow {
                label: c.label.into(),
                value: self.keymap.shortcut(&c.action).unwrap_or_default(),
                help: "Entrée puis la nouvelle touche. Suppr ou r : touche d'origine.".into(),
                control: Control::Key,
                changed,
                target: Target::Binding(c.name),
            }
        })
    }

    /// The rows of the window, in the order shown.
    pub fn settings_rows(&self) -> Vec<SettingRow> {
        let Some(window) = &self.settings else { return Vec::new() };
        if !window.searching {
            let category = CATEGORIES[window.category];
            if window.category == CATEGORIES.len() - 1 {
                return self.binding_rows().collect();
            }
            let wanted = (0..SETTINGS.len()).filter(|&i| SETTINGS[i].category == category);
            return wanted.map(|i| self.setting_row(i)).collect();
        }
        let mut rows: Vec<Option<SettingRow>> = (0..SETTINGS.len())
            .map(|i| Some(self.setting_row(i)))
            .chain(self.binding_rows().map(Some))
            .collect();
        let keys: Vec<String> = rows
            .iter()
            .flatten()
            .map(|row| match row.target {
                Target::Setting(i) => format!("{} : {}", SETTINGS[i].category, row.label),
                Target::Binding(_) => format!("Raccourci : {}", row.label),
            })
            .collect();
        let found = rank(&window.query.text, keys.iter().map(String::as_str));
        found.into_iter().filter_map(|i| rows[i].take()).collect()
    }

    pub(super) fn open_settings(&mut self) {
        self.close_completion();
        (self.palette, self.prompt, self.link) = (None, None, None);
        self.settings = Some(SettingsWindow::default());
    }

    /// Called by the UI once it has placed the window.
    pub fn set_settings_areas(&mut self, areas: SettingsAreas) {
        self.view.screen.settings = areas;
        let height = usize::from(areas.list.height);
        if let Some(window) = self.settings.as_mut()
            && height > 0
        {
            window.top = window.top.clamp((window.row + 1).saturating_sub(height), window.row);
        }
    }

    fn show_category(&mut self, category: usize) {
        if let Some(window) = self.settings.as_mut() {
            *window = SettingsWindow { category, ..Default::default() };
        }
    }

    /// Changes the value of a row, or waits for its new key.
    fn step_row(&mut self, row: usize, delta: i64) {
        let Some(target) = self.settings_rows().get(row).map(|r| r.target) else { return };
        if let Some(window) = self.settings.as_mut() {
            window.row = row;
        }
        match target {
            Target::Setting(index) => self.change_setting(index, delta),
            Target::Binding(name) => {
                if let Some(window) = self.settings.as_mut() {
                    window.capture = Some(name);
                }
            }
        }
    }

    fn reset_row(&mut self) {
        let Some(row) = self.settings.as_ref().map(|w| w.row) else { return };
        match self.settings_rows().get(row).map(|r| r.target) {
            Some(Target::Setting(index)) => self.reset_setting(index),
            Some(Target::Binding(name)) => self.reset_binding(name),
            None => {}
        }
    }

    /// The key pressed while a shortcut is being chosen.
    pub(super) fn capture_key(&mut self, event: KeyEvent) {
        let Some(name) = self.settings.as_mut().and_then(|w| w.capture.take()) else { return };
        if event.code != KeyCode::Esc {
            self.bind_key(name, event);
        }
    }

    pub(super) fn capturing(&self) -> bool {
        self.settings.as_ref().is_some_and(|w| w.capture.is_some())
    }

    pub(super) fn settings_action(&mut self, action: Action) {
        use Action::*;
        let count = self.settings_rows().len();
        let Some(window) = self.settings.as_mut() else { return };
        let last = count.saturating_sub(1);
        let (row, category, pages) = (window.row, window.category, CATEGORIES.len());
        let searching = window.searching;
        // Outside the search, letters are commands.
        let action = match action {
            InsertChar(c) if !searching => match c {
                'q' => SettingsClose,
                'j' => Move(Motion::Down),
                'k' => Move(Motion::Up),
                'h' => Move(Motion::Left),
                'l' => Move(Motion::Right),
                ' ' => Confirm,
                'r' => Delete,
                'o' => OpenConfig,
                't' => ThemeMarket,
                '/' => {
                    (window.searching, window.row, window.top) = (true, 0, 0);
                    return;
                }
                '1'..='9' => SettingsCategory(c as usize - '1' as usize),
                _ => return,
            },
            Paste => InsertText(self.clipboard.get()),
            other => other,
        };
        match action {
            Move(Motion::Up) => window.row = if row == 0 { last } else { row - 1 },
            Move(Motion::Down) => window.row = if row >= last { 0 } else { row + 1 },
            Move(Motion::PageUp) => window.row = row.saturating_sub(PAGE),
            Move(Motion::PageDown) => window.row = (row + PAGE).min(last),
            Move(Motion::Home | Motion::DocStart) => window.row = 0,
            Move(Motion::End | Motion::DocEnd) => window.row = last,
            Move(Motion::Left) => self.step_row(row, -1),
            Move(Motion::Right) | Confirm | Newline => self.step_row(row, 1),
            SettingsStep { row, delta } => self.step_row(row, delta),
            SettingsRow(row) => window.row = row.min(last),
            Indent => self.show_category((category + 1) % pages),
            Outdent => self.show_category((category + pages - 1) % pages),
            SettingsCategory(wanted) if wanted < pages => self.show_category(wanted),
            Delete => self.reset_row(),
            Cancel if searching => self.show_category(category),
            Cancel | SettingsClose | Settings => self.settings = None,
            OpenConfig => {
                self.settings = None;
                self.open_config();
            }
            ThemeMarket => self.open_market(),
            Quit => {
                self.settings = None;
                self.run(Quit);
            }
            Backspace if searching && window.query.text.is_empty() => {
                self.show_category(category);
            }
            other => {
                if searching && window.query.edit(&other) {
                    (window.row, window.top) = (0, 0);
                }
            }
        }
    }

    pub(super) fn settings_mouse(&mut self, event: MouseEvent) -> Option<Action> {
        use MouseEventKind as K;
        let areas = self.screen().settings;
        let at = (event.column, event.row).into();
        match event.kind {
            K::ScrollUp => return Some(Action::Move(Motion::Up)),
            K::ScrollDown => return Some(Action::Move(Motion::Down)),
            K::Down(MouseButton::Left) => {}
            _ => return None,
        }
        if areas.close.contains(at) || !areas.frame.contains(at) {
            return Some(Action::SettingsClose);
        }
        let window = self.settings.as_ref()?;
        if areas.categories.contains(at) {
            let first = first_category(window.category, areas.categories.height);
            let index = first + usize::from(event.row - areas.categories.y);
            return Some(Action::SettingsCategory(index));
        }
        if !areas.list.contains(at) {
            return None;
        }
        let index = window.top + usize::from(event.row - areas.list.y);
        let rows = self.settings_rows();
        let row = rows.get(index)?;
        // The value sits at the right end of the row.
        let end = areas.list.right().saturating_sub(1);
        let start = end.saturating_sub(row.display().width() as u16);
        if !(start..end).contains(&event.column) {
            return Some(Action::SettingsRow(index));
        }
        let back = row.control == Control::Stepper && event.column <= start + 1;
        Some(Action::SettingsStep { row: index, delta: if back { -1 } else { 1 } })
    }
}
