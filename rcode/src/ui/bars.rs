//! Status bar and input bar.
use super::{clean, tabs};
use crate::app::{App, Pending, Prompt, PromptKind};
use crate::icons;
use crate::vim::Mode;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

/// The two ends of the status bar; `icons` needs a Nerd Font.
pub fn status_text(app: &App, icons: bool) -> (String, String) {
    let doc = app.doc();
    let id = app.view().doc;
    let problems = app.problems(id);
    let name = tabs::name(doc);
    let mut left = " ".to_string();
    if icons {
        left += icons::entry(&name, false, false, true).0;
        left.push(' ');
    }
    left += &name;
    if doc.is_modified() {
        left += " ●";
    }
    for (level, sign) in [(1, "✗"), (2, "▲")] {
        let count = problems.iter().filter(|p| p.severity == level).count();
        if count > 0 {
            left += &format!("  {sign} {count}");
        }
    }
    let row = doc.line_of(doc.cursor());
    let here = problems.iter().filter(|p| p.line == row).min_by_key(|p| p.severity);
    if !app.status().is_empty() {
        left += &format!("  {}", app.status());
    } else if let Some(problem) = here {
        left += &format!("  {}", problem.message.lines().next().unwrap_or(""));
    }
    if app.suggesting() {
        left += "  ✦";
    }
    if let Some(task) = app.server_progress() {
        left += &format!("  ⟳ {task}");
    }
    if let Some(mode) = app.vim_mode() {
        let mode = match mode {
            Mode::Normal => "NORMAL",
            Mode::Insert => "INSERTION",
            Mode::Visual => "VISUEL",
            Mode::VisualLine => "VISUEL LIGNE",
        };
        left = format!(" {mode} {} {left}", app.vim_pending());
    }
    let (line, col) = doc.line_col(doc.cursor());
    let ending = format!("{:?}", doc.line_ending()).to_uppercase();
    let plain = if app.highlighter().is_plain(id) { " (sans couleurs)" } else { "" };
    let language =
        app.highlighter().language(id).map_or(String::new(), |l| format!(" {l}{plain} "));
    let branch = app.branch().map_or(String::new(), |b| {
        let icon = if icons { "\u{e725}" } else { "⎇" };
        format!(" {icon} {} ", clean(b))
    });
    let right = format!("{branch} Lg {}, Col {}  {ending}  UTF-8 {language}", line + 1, col + 1);

    // A picture has no lines: show its size and format.
    let right = match doc.is_image() {
        true => {
            let pixels = app.picture_pixels(id);
            let size = pixels.map_or(String::new(), |(w, h)| format!("{w}×{h}  "));
            let format = doc.path().and_then(|p| p.extension()).unwrap_or_default();
            format!("{branch} {size}{} ", format.to_string_lossy().to_uppercase())
        }
        false => right,
    };
    (clean(&left), right)
}

pub fn status(frame: &mut Frame, app: &App, area: Rect) {
    let (left, right) = status_text(app, app.config().ui.icons);
    let theme = app.theme();
    frame.render_widget(Paragraph::new(left).style(theme.status), area);
    let width = (right.width() as u16).min(area.width);
    let corner = Rect { x: area.right() - width, width, ..area };
    frame.render_widget(Paragraph::new(right).style(theme.status), corner);
}

fn question(app: &App, pending: &Pending) -> String {
    match pending {
        Pending::Quit { unsaved, running } => {
            let mut reasons = Vec::new();
            if *unsaved > 0 {
                reasons.push(format!("{unsaved} fichier(s) non enregistré(s)."));
            }
            if *running > 0 {
                reasons.push(format!("{running} terminal(aux) avec une commande en cours."));
            }
            format!("{} Quitter ?", reasons.join(" "))
        }
        Pending::CloseTerminal(_) => "Une commande est en cours. Fermer le terminal ?".into(),
        Pending::Close => "Modifications non enregistrées. Fermer ?".to_string(),
        Pending::ClosePane => "Modifications non enregistrées. Fermer le panneau ?".to_string(),
        Pending::Overwrite(path) => {
            let path = app.display_path(path);
            format!("{path} existe ou a changé sur le disque. Écraser ?")
        }
        Pending::Delete(path) => {
            let folder = path.symlink_metadata().is_ok_and(|m| m.is_dir());
            let what = if folder { "le dossier et tout son contenu :" } else { "le fichier" };
            match app.trash_in_use() {
                Some(_) => format!("Mettre à la corbeille {what} {} ?", app.display_path(path)),
                None => format!("Supprimer définitivement {what} {} ?", app.display_path(path)),
            }
        }
    }
}

/// What the input bar says around its fields.
pub enum PromptText {
    /// A yes or no question.
    Question(String),
    /// One label for each field, and the keys that matter.
    Fields(Vec<String>, &'static str),
}

pub fn prompt_text(app: &App, p: &Prompt) -> PromptText {
    const NAME: &str = "Entrée · Échap";
    let folder = |base: &std::path::Path| {
        let shown = app.display_path(base);
        match shown.is_empty() {
            true => String::new(),
            false => format!(" dans {}", clean(&shown)),
        }
    };
    let (labels, hint): (Vec<String>, &str) = match &p.kind {
        PromptKind::Open => (vec!["Ouvrir : ".into()], NAME),
        PromptKind::SaveAs => (vec!["Enregistrer sous : ".into()], NAME),
        PromptKind::NewFile(base) => (vec![format!("Nouveau fichier{} : ", folder(base))], NAME),
        PromptKind::NewFolder(base) => (vec![format!("Nouveau dossier{} : ", folder(base))], NAME),
        PromptKind::Rename(_) => (vec!["Renommer en : ".into()], NAME),
        PromptKind::RenameSymbol(_) => (vec!["Renommer le symbole en : ".into()], NAME),
        PromptKind::VimCommand => (vec![":".into()], ""),
        PromptKind::VimSearch { forward, .. } => {
            (vec![if *forward { "/".into() } else { "?".into() }], "")
        }
        PromptKind::Find => (vec!["Rechercher : ".into()], "Entrée/↓ ↑ · Ctrl+T casse · Échap"),
        PromptKind::Replace => (
            vec!["Rechercher : ".into(), "Remplacer  : ".into()],
            "Tab · Entrée remplace · Ctrl+A tout · Ctrl+T casse · Échap",
        ),
        PromptKind::Confirm(pending) => {
            // The answer keys come first so that a long path cannot hide them.
            let line = format!("(o/n) {}", clean(&question(app, pending)));
            return PromptText::Question(line);
        }
    };
    PromptText::Fields(labels, hint)
}

/// Draws the input bar and returns the position of its cursor.
pub fn prompt(frame: &mut Frame, app: &App, p: &Prompt, area: Rect) -> Option<Position> {
    let theme = app.theme();
    let (labels, hint) = match prompt_text(app, p) {
        PromptText::Question(line) => {
            frame.render_widget(Paragraph::new(line).style(theme.label), area);
            return None;
        }
        PromptText::Fields(labels, hint) => (labels, hint),
    };
    let mut cursor = None;
    for (i, (field, label)) in p.fields.iter().zip(&labels).enumerate() {
        if i as u16 >= area.height {
            break;
        }
        let row = Rect { y: area.y + i as u16, height: 1, ..area };
        let label_width = label.width() as u16;
        let before = clean(&field.text[..field.byte_at(field.cursor)]).width();
        // Scroll long input so that the cursor stays visible.
        let room = usize::from(row.width.saturating_sub(label_width + 1));
        let skip = before.saturating_sub(room);
        let mut spans = vec![Span::styled(label.clone(), theme.label)];
        let shown = clean(&field.text);
        let mut skipped = 0;
        let tail: String = shown
            .chars()
            .skip_while(|c| {
                let hide = skipped < skip;
                skipped += c.to_string().width();
                hide
            })
            .collect();
        spans.push(Span::raw(tail));
        if i == 0 {
            let case = if p.is_search() && p.case_sensitive { "  [Aa]" } else { "" };
            spans.push(Span::styled(format!("{case}   {hint}"), theme.hint));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), row);
        if i == p.active {
            let x = row.x + label_width + (before - skip) as u16;
            cursor = (x < row.right()).then(|| Position::new(x, row.y));
        }
    }
    cursor
}
