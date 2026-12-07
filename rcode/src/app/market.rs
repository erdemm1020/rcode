//! The theme market: its window, installing, using and removing themes.
use super::{App, Field, Message};
use crate::action::Action;
use crate::market::{self, Entry, INDEX, Source};
use crate::text::Motion;
use crate::theme::{BUILTIN, Theme};
use crate::workspace::palette::rank;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

/// Rows moved by a page key.
const PAGE: usize = 10;
const INCLUDED: [(&str, &str); 3] =
    [("one-dark", "One Dark"), ("one-light", "One Light"), ("terminal", "Couleurs du terminal")];

#[derive(Default)]
pub struct MarketWindow {
    /// Selected row of those shown.
    pub row: usize,
    /// First visible row.
    pub top: usize,
    pub searching: bool,
    pub query: Field,
    /// Theme whose removal waits for a second press.
    confirm: Option<String>,
}

#[derive(Default)]
pub(super) struct State {
    window: Option<MarketWindow>,
    /// Shipped with the program.
    catalogue: Vec<Entry>,
    /// Found online and not shipped.
    online: Vec<Entry>,
    source: Option<Source>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ThemeState {
    Used,
    /// Comes with the program.
    Included,
    Installed,
    Available,
}

pub struct ThemeRow {
    pub name: String,
    pub title: String,
    /// Whose scheme and under which licence, or where it comes from.
    pub origin: String,
    pub state: ThemeState,
}

/// Where the window was drawn.
#[derive(Default, Clone, Copy)]
pub struct MarketAreas {
    pub frame: Rect,
    pub close: Rect,
    /// The rows inside the list box.
    pub list: Rect,
}

/// What came from the network.
pub enum Reply {
    Index(Result<Vec<Entry>, String>),
    Theme { name: String, uses: bool, text: Result<String, String> },
}

fn included(name: &str) -> bool {
    BUILTIN.iter().any(|b| b.0 == name)
}

fn listed(entry: &Entry) -> (String, String, String) {
    let origin = format!("d'après {} · {}", entry.after, entry.licence);
    (entry.name.clone(), entry.title.clone(), origin)
}

impl App {
    pub fn market(&self) -> Option<&MarketWindow> {
        self.market.window.as_ref()
    }

    /// Where newer themes are read from; without it, only those shipped.
    pub fn set_theme_source(&mut self, source: Source) {
        self.market.source = Some(source);
    }

    /// The themes of the window, in the order shown.
    pub fn market_rows(&self) -> Vec<ThemeRow> {
        let Some(window) = &self.market.window else { return Vec::new() };
        let own = INCLUDED.map(|(n, t)| (n.to_string(), t.to_string(), "fourni avec rcode".into()));
        let mut all: Vec<(String, String, String)> = own.into();
        all.extend(self.market.catalogue.iter().map(listed));
        for entry in &self.market.online {
            if !all.iter().any(|t| t.0 == entry.name) {
                all.push(listed(entry));
            }
        }
        // The user's own files, and themes installed from an earlier update.
        for name in self.themes() {
            if !all.iter().any(|t| t.0 == name) {
                all.push((name.clone(), name, "dans votre dossier themes".into()));
            }
        }
        let folder = self.themes_folder();
        let rows = all.into_iter().map(|(name, title, origin)| {
            let installed = folder.as_ref().is_some_and(|f| market::file(f, &name).exists());
            let state = if name == self.config.ui.theme {
                ThemeState::Used
            } else if included(&name) {
                ThemeState::Included
            } else if installed {
                ThemeState::Installed
            } else {
                ThemeState::Available
            };
            ThemeRow { name, title, origin, state }
        });
        if !window.searching {
            return rows.collect();
        }
        let mut rows: Vec<Option<ThemeRow>> = rows.map(Some).collect();
        let keys: Vec<String> =
            rows.iter().flatten().map(|r| format!("{} {}", r.title, r.name)).collect();
        let found = rank(&window.query.text, keys.iter().map(String::as_str));
        found.into_iter().filter_map(|i| rows[i].take()).collect()
    }

    /// The selected theme as it would look; nothing for one still online.
    pub fn market_preview(&self) -> Option<Theme> {
        let rows = self.market_rows();
        let name = &rows.get(self.market.window.as_ref()?.row)?.name;
        let folder = self.themes_folder();
        let installed = folder.as_ref().is_some_and(|f| market::file(f, name).exists());
        match market::bundled(name).filter(|_| !installed) {
            Some(text) => Theme::from_text(text).ok(),
            None if installed || included(name) => Some(Theme::load(name, folder.as_deref()).0),
            None => None,
        }
    }

    pub(super) fn open_market(&mut self) {
        self.close_completion();
        (self.palette, self.prompt, self.link, self.settings) = (None, None, None, None);
        self.market.catalogue = market::catalogue();
        self.market.window = Some(MarketWindow::default());
        let used = self.market_rows().iter().position(|r| r.state == ThemeState::Used);
        if let Some(window) = self.market.window.as_mut() {
            window.row = used.unwrap_or(0);
        }
    }

    /// Called by the UI once it has placed the window.
    pub fn set_market_areas(&mut self, areas: super::MarketAreas) {
        self.view.screen.market = areas;
        let height = usize::from(areas.list.height);
        if let Some(window) = self.market.window.as_mut()
            && height > 0
        {
            window.top = window.top.clamp((window.row + 1).saturating_sub(height), window.row);
        }
    }

    pub(super) fn market_action(&mut self, action: Action) {
        use Action::*;
        let count = self.market_rows().len();
        let Some(window) = self.market.window.as_mut() else { return };
        let (last, row, searching) = (count.saturating_sub(1), window.row, window.searching);
        let confirm = window.confirm.take();
        // Outside the search, letters are commands.
        let action = match action {
            InsertChar(c) if !searching => match c {
                'q' => MarketClose,
                'j' => Move(Motion::Down),
                'k' => Move(Motion::Up),
                ' ' => Confirm,
                'd' => Delete,
                'i' => return self.choose_theme(row, false),
                'u' => return self.update_market(),
                '/' => {
                    (window.searching, window.row, window.top) = (true, 0, 0);
                    return;
                }
                _ => return,
            },
            Paste => InsertText(self.clipboard.get()),
            other => other,
        };
        let leave_search = |window: &mut MarketWindow| *window = MarketWindow::default();
        match action {
            Move(Motion::Up) => window.row = if row == 0 { last } else { row - 1 },
            Move(Motion::Down) => window.row = if row >= last { 0 } else { row + 1 },
            Move(Motion::PageUp) => window.row = row.saturating_sub(PAGE),
            Move(Motion::PageDown) => window.row = (row + PAGE).min(last),
            Move(Motion::Home | Motion::DocStart) => window.row = 0,
            Move(Motion::End | Motion::DocEnd) => window.row = last,
            MarketRow(wanted) => window.row = wanted.min(last),
            Confirm | Newline => self.choose_theme(row, true),
            MarketUse(wanted) => self.choose_theme(wanted, true),
            Delete => self.remove_theme(row, confirm),
            Cancel if searching => leave_search(window),
            Cancel | MarketClose | ThemeMarket => self.market.window = None,
            Settings => {
                self.market.window = None;
                self.open_settings();
            }
            Quit => {
                self.market.window = None;
                self.run(Quit);
            }
            Backspace if searching && window.query.text.is_empty() => leave_search(window),
            other => {
                if searching && window.query.edit(&other) {
                    (window.row, window.top) = (0, 0);
                }
            }
        }
    }

    /// Installs the theme of a row when needed; `uses`: and switches to it.
    fn choose_theme(&mut self, row: usize, uses: bool) {
        let Some((name, state)) = self.market_rows().get(row).map(|r| (r.name.clone(), r.state))
        else {
            return;
        };
        if let Some(window) = self.market.window.as_mut() {
            window.row = row;
        }
        if state != ThemeState::Available {
            match uses {
                true => self.set_theme(&name),
                false => self.notify("Thème déjà installé"),
            }
            return;
        }
        if let Some(text) = market::bundled(&name) {
            return self.theme_arrived(&name, uses, Ok(text.to_string()));
        }
        let file = format!("{name}.toml");
        self.fetch(&file, move |text| Reply::Theme { name, uses, text });
    }

    fn theme_arrived(&mut self, name: &str, uses: bool, text: Result<String, String>) {
        let Some(folder) = self.themes_folder() else {
            return self.notify("Pas de dossier de configuration : thème non installé");
        };
        match text.and_then(|text| market::install(&folder, name, &text)) {
            Ok(()) if uses => self.set_theme(name),
            Ok(()) => self.notify(&format!("Thème {name} installé")),
            Err(e) => self.notify(&format!("Thème {name} non installé : {e}")),
        }
    }

    fn remove_theme(&mut self, row: usize, confirm: Option<String>) {
        let rows = self.market_rows();
        let Some(entry) = rows.get(row) else { return };
        let (name, title) = (entry.name.clone(), entry.title.clone());
        if included(&name) {
            return self.notify("Thème fourni avec rcode : il reste");
        }
        let Some(file) = self.themes_folder().map(|f| market::file(&f, &name)) else { return };
        if !file.exists() {
            return self.notify("Thème non installé");
        }
        let known = |e: &Entry| e.name == name;
        if !self.market.catalogue.iter().chain(&self.market.online).any(known) {
            return self.notify("Votre propre thème : retirez son fichier du dossier themes");
        }
        if confirm.as_deref() != Some(name.as_str()) {
            let changed = market::bundled(&name)
                .is_some_and(|t| std::fs::read_to_string(&file).is_ok_and(|now| now != t));
            let lost = if changed { " (vos modifications seront perdues)" } else { "" };
            self.notify(&format!("Suppr encore pour retirer {title}{lost}"));
            if let Some(window) = self.market.window.as_mut() {
                window.confirm = Some(name);
            }
            return;
        }
        if let Err(e) = std::fs::remove_file(&file) {
            return self.notify(&format!("Thème non retiré : {e}"));
        }
        if self.config.ui.theme == name {
            self.set_theme("one-dark");
        }
        self.notify(&format!("Thème {title} retiré"));
    }

    fn update_market(&mut self) {
        self.notify("Recherche de nouveaux thèmes…");
        self.fetch(INDEX, |text| Reply::Index(text.and_then(|t| market::parse_index(&t))));
    }

    /// Reads a file of the online market, on a thread when the editor runs.
    fn fetch(
        &mut self,
        file: &str,
        reply: impl FnOnce(Result<String, String>) -> Reply + Send + 'static,
    ) {
        let Some(source) = self.market.source.clone() else {
            return self.notify("Marché en ligne indisponible");
        };
        let file = file.to_string();
        match self.messages.clone() {
            Some(messages) => {
                std::thread::spawn(move || {
                    // Fails only while quitting.
                    let _ = messages.send(Message::Market(reply(source(&file))));
                });
            }
            None => {
                let answer = reply(source(&file));
                self.market_reply(answer);
            }
        }
    }

    pub(super) fn market_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Index(Ok(entries)) => {
                let shipped = &self.market.catalogue;
                let new: Vec<Entry> = entries
                    .into_iter()
                    .filter(|e| !shipped.iter().any(|s| s.name == e.name))
                    .collect();
                self.status.clear();
                match new.len() {
                    0 => self.notify("Marché à jour : aucun nouveau thème"),
                    n => self.notify(&format!("{n} nouveaux thèmes")),
                }
                self.market.online = new;
            }
            Reply::Index(Err(e)) => {
                self.status.clear();
                self.notify(&format!("Mise à jour du marché : {e}"));
            }
            Reply::Theme { name, uses, text } => self.theme_arrived(&name, uses, text),
        }
    }

    pub(super) fn market_mouse(&mut self, event: MouseEvent) -> Option<Action> {
        use MouseEventKind as K;
        let areas = self.screen().market;
        let at = (event.column, event.row).into();
        match event.kind {
            K::ScrollUp => return Some(Action::Move(Motion::Up)),
            K::ScrollDown => return Some(Action::Move(Motion::Down)),
            K::Down(MouseButton::Left) => {}
            _ => return None,
        }
        if areas.close.contains(at) || !areas.frame.contains(at) {
            return Some(Action::MarketClose);
        }
        if !areas.list.contains(at) {
            return None;
        }
        let window = self.market.window.as_ref()?;
        let index = window.top + usize::from(event.row - areas.list.y);
        if index >= self.market_rows().len() {
            return None;
        }
        Some(match index == window.row {
            true => Action::MarketUse(index),
            false => Action::MarketRow(index),
        })
    }
}
