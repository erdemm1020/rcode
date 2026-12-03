//! The text area and its line numbers.
use crate::app::{App, PaneArea};
use crate::git::Change;
use crate::icons;
use crate::syntax::paint;
use crate::text::layout::{grapheme_width, graphemes, skip_to, symbol};
use crate::text::search::Matcher;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;

/// Draws the visible lines of a pane and returns where the cursor goes, if visible.
/// Only the focused pane shows a cursor, a selection and search matches.
pub fn draw(buf: &mut Buffer, app: &App, pane: &PaneArea, focused: bool) -> Option<Position> {
    let shown = app.workspace().pane_by_id(pane.pane)?;
    let tab = shown.views.get(shown.active)?;
    let doc = app.workspace().document(tab.doc);
    let (area, gutter) = (pane.text, pane.gutter);
    let width = usize::from(area.width - gutter);
    let cursor_line = focused.then(|| doc.line_of(doc.cursor()));
    let selection = app.selection().filter(|_| focused);
    let search = app.prompt().filter(|p| focused && p.is_search()).and_then(|p| {
        let query = &p.fields[0].text;
        let len = query.chars().count();
        (len > 0).then(|| (Matcher::new(query, p.case_sensitive), len))
    });
    let theme = app.theme();
    let syntax = app.highlighter().tree(tab.doc);
    let problems = app.problems(tab.doc);
    let changes = app.git_marks(tab.doc);
    let icons_on = app.config().ui.icons;
    let link = app.link().filter(|l| l.0 == pane.pane).map(|l| l.1);
    let mut cursor = None;

    for (row, y) in (area.top()..area.bottom()).enumerate() {
        // Another view may have deleted the lines this one was showing.
        let line = tab.top.min(doc.rope().len_lines() - 1) + row;
        if line >= doc.rope().len_lines() {
            break;
        }
        if gutter > 0 {
            let worst = problems.iter().filter(|p| p.line == line).map(|p| p.severity).min();
            let style = match worst {
                Some(1) => theme.error_gutter,
                Some(2) => theme.warning_gutter,
                Some(_) => theme.information,
                None if Some(line) == cursor_line => theme.gutter_current,
                None => theme.gutter,
            };
            let sign = worst.map_or(" ", |level| icons::severity(level, icons_on));
            let number = format!("{:>w$}{sign}", line + 1, w = usize::from(gutter) - 1);
            buf.set_stringn(area.x, y, number, usize::from(gutter), style);
            if let Ok(found) = changes.binary_search_by_key(&line, |c| c.0) {
                let (symbol, style) = match changes[found].1 {
                    Change::Added => ("▎", theme.git_added),
                    Change::Modified => ("▎", theme.git_modified),
                    Change::Removed => ("▁", theme.git_deleted),
                };
                buf.set_stringn(area.x, y, symbol, 1, style);
            }
        }
        let x_of = |col: usize| area.x + gutter + (col - tab.left) as u16;
        let base = match Some(line) == cursor_line && selection.is_none() {
            true => theme.text.patch(theme.current_line),
            false => theme.text,
        };
        // A diff is coloured by the first character of each line.
        let base = match doc.title().and(doc.rope().line(line).chars().next()) {
            Some('+') => base.patch(theme.git_added),
            Some('-') => base.patch(theme.git_deleted),
            Some('@') => base.patch(theme.syntax("keyword")),
            _ => base,
        };
        buf.set_style(Rect { x: area.x + gutter, y, width: width as u16, height: 1 }, base);
        // Only the part of the line that can be seen is read.
        let prefix = doc.line_prefix(line, (tab.left + width).saturating_mul(4) + 64);
        // Skip what is scrolled out on the left.
        let (byte, mut idx, mut col) = skip_to(&prefix, tab.left, doc.tab_width);
        let len = search.as_ref().map_or(0, |s| s.1);
        // A match may begin just before the left edge.
        let back = len.min(idx);
        let from = prefix[..byte].char_indices().rev().take(back).last().map_or(byte, |c| c.0);
        let matches: Vec<usize> = search
            .iter()
            .flat_map(|(m, _)| m.matches(prefix[from..].chars()))
            .map(|m| m + idx - back)
            .collect();
        let start = doc.line_start(line);
        let selected = |idx: usize| selection.as_ref().is_some_and(|r| r.contains(&(start + idx)));
        // Colour classes and errors are located in bytes from the start of the line.
        let line_byte = doc.rope().line_to_byte(line);
        let painted = syntax.map_or_else(Vec::new, |(grammar, tree)| {
            paint(grammar, tree, doc.rope(), line_byte + byte..line_byte + prefix.len())
        });
        // Underlined chars of this line, the most severe last so that it wins.
        let content = doc.line_end(line) - start;
        let mut marks: Vec<(usize, usize, u8)> = problems
            .iter()
            .filter(|p| p.range.start <= start + content && p.range.end >= start)
            .map(|p| {
                // At least one cell, and nothing past the end of this line.
                let from = p.range.start.saturating_sub(start).min(content);
                let to = p.range.end.saturating_sub(start).min(content);
                (from, to.max(from + 1), p.severity)
            })
            .collect();
        marks.sort_by_key(|m| std::cmp::Reverse(m.2));
        let underline = |idx: usize, mut style: Style| {
            for (_, _, severity) in marks.iter().filter(|m| (m.0..m.1).contains(&idx)) {
                style = style.patch(match severity {
                    1 => theme.error,
                    2 => theme.warning,
                    _ => theme.information,
                });
            }
            style
        };
        let mut at = byte;
        for g in graphemes(&prefix[byte..]) {
            if col >= tab.left + width {
                break;
            }
            let w = grapheme_width(g, col, doc.tab_width);
            if col + w > tab.left {
                let mut style = base;
                if let Some((grammar, _)) = syntax
                    && let Some(Some(class)) = painted.get(at - byte)
                {
                    style = style.patch(theme.syntax(grammar.capture_name(*class)));
                }
                if selected(idx) {
                    style = style.patch(theme.selection);
                } else if matches.iter().any(|&m| (m..m + len).contains(&idx)) {
                    style = style.patch(theme.search_match);
                }
                style = underline(idx, style);
                if link.as_ref().is_some_and(|l| l.contains(&(start + idx))) {
                    style = style.patch(theme.link);
                }
                if g != "\t" && col >= tab.left && col + w <= tab.left + width {
                    buf.set_stringn(x_of(col), y, symbol(g), w, style);
                } else {
                    // Tabs, and wide characters cut by an edge, show as blanks.
                    for c in col.max(tab.left)..(col + w).min(tab.left + width) {
                        buf.set_stringn(x_of(c), y, " ", 1, style);
                    }
                }
            }
            col += w;
            idx += g.chars().count();
            at += g.len();
        }
        let visible = |c: usize| c >= tab.left && c < tab.left + width;
        // After the text: a selected line break, or a token missing at the end.
        if start + idx == doc.line_end(line) && visible(col) {
            let mut style = base;
            if selected(idx) {
                style = style.patch(theme.selection);
            }
            buf.set_stringn(x_of(col), y, " ", 1, underline(idx, style));
        }
        if Some(line) == cursor_line {
            let col = doc.visual_col(doc.cursor());
            cursor = visible(col).then(|| Position::new(x_of(col), y));
            if let Some(text) = app.suggestion().filter(|_| visible(col)) {
                let extra = text.lines().count().saturating_sub(1);
                let mut shown = text.lines().next().unwrap_or("").replace('\t', " ");
                if extra > 0 {
                    shown += &format!(" ⏎ +{extra}");
                }
                let room = tab.left + width - col;
                buf.set_stringn(x_of(col), y, shown, room, base.patch(theme.ghost));
            }
        }
    }
    cursor
}
