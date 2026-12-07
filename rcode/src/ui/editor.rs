//! The text area and its line numbers.
use crate::app::{App, PaneArea};
use crate::git::Change;
use crate::icons;
use crate::syntax::{colors, paint_layers};
use crate::text::layout::{grapheme_width, graphemes, skip_to, symbol};
use crate::text::search::Matcher;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};

/// A colour value shown as it is: the one place where it does not come from the theme.
fn swatch((r, g, b): (u8, u8, u8)) -> Style {
    let light = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) > 140_000;
    let text = if light { Color::Black } else { Color::White };
    Style::new().bg(Color::Rgb(r, g, b)).fg(text)
}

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
    let layers = app.highlighter().layers(tab.doc);
    let previews = app.previews_colors(tab.doc);
    let problems = app.problems(tab.doc);
    let changes = app.git_marks(tab.doc);
    let icons_on = app.config().ui.icons;
    let link = app.link().filter(|l| l.0 == pane.pane).map(|l| l.1);
    let mut cursor = None;
    let rows = app.text_rows(pane);
    let mut y = area.top();

    for group in rows.chunk_by(|a, b| a.line == b.line) {
        let (line, head) = (group[0].line, &group[0]);
        let top = y;
        y += group.len() as u16;
        if gutter > 0 {
            for below in top + 1..y {
                buf.set_stringn(
                    area.x,
                    below,
                    " ".repeat(gutter.into()),
                    gutter.into(),
                    theme.gutter,
                );
            }
        }
        if gutter > 0 && head.first {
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
            buf.set_stringn(area.x, top, number, usize::from(gutter), style);
            if let Ok(found) = changes.binary_search_by_key(&line, |c| c.0) {
                let (symbol, style) = match changes[found].1 {
                    Change::Added => ("▎", theme.git_added),
                    Change::Modified => ("▎", theme.git_modified),
                    Change::Removed => ("▁", theme.git_deleted),
                };
                buf.set_stringn(area.x, top, symbol, 1, style);
            }
        } else if gutter > 0 {
            buf.set_stringn(area.x, top, " ".repeat(gutter.into()), gutter.into(), theme.gutter);
        }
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
        let band = Rect { x: area.x + gutter, y: top, width: width as u16, height: y - top };
        buf.set_style(band, base);
        // Only the part of the line that can be seen is read.
        let end = group[group.len() - 1].to;
        let prefix = doc.line_prefix(line, end.saturating_mul(4) + 64);
        // Skip what is scrolled out on the left, or in the rows above.
        let (byte, mut idx, mut col) = match head.start {
            Some((byte, ch)) => (byte, ch, head.from),
            None => skip_to(&prefix, head.from, doc.tab_width),
        };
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
            paint_layers(
                grammar,
                tree,
                layers,
                doc.rope(),
                line_byte + byte..line_byte + prefix.len(),
            )
        });
        // Colour values written in the code.
        let swatches = match syntax {
            Some((grammar, _)) if previews => {
                let class = |at: usize| {
                    let found = painted.get(at.saturating_sub(byte)).copied().flatten();
                    found.map(|c| grammar.capture_name(c))
                };
                let mut hits = colors(&prefix);
                // Text is not code, an id is not a value, nor is a link. The second
                // byte tells: a leading `#` is punctuation either way.
                hits.retain(|h| {
                    let before = &prefix[..h.range.start];
                    let link = before.ends_with("href=\"") || before.ends_with("href='");
                    h.range.end > byte
                        && !link
                        && class(h.range.start + 1)
                            .is_some_and(|c| c != "constructor" && (!h.named || c == "constant"))
                });
                hits
            }
            _ => Vec::new(),
        };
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
        let mut part = 0;
        for g in graphemes(&prefix[byte..]) {
            while part < group.len() && col >= group[part].to {
                part += 1;
            }
            let Some(shown) = group.get(part) else { break };
            let (from, limit) = (shown.from, shown.from + width);
            let y = top + part as u16;
            let w = grapheme_width(g, col, doc.tab_width);
            if col + w > from {
                let mut style = base;
                if let Some((grammar, _)) = syntax
                    && let Some(Some(class)) = painted.get(at - byte)
                {
                    style = style.patch(theme.syntax(grammar.capture_name(*class)));
                }
                if let Some(hit) = swatches.iter().find(|h| h.range.contains(&at)) {
                    style = style.patch(swatch(hit.rgb));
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
                let x_of = |c: usize| area.x + gutter + (c - from) as u16;
                if g != "\t" && col >= from && col + w <= limit {
                    buf.set_stringn(x_of(col), y, symbol(g), w, style);
                } else {
                    // Tabs, and wide characters cut by an edge, show as blanks.
                    for c in col.max(from)..(col + w).min(limit) {
                        buf.set_stringn(x_of(c), y, " ", 1, style);
                    }
                }
            }
            col += w;
            idx += g.chars().count();
            at += g.len();
        }
        // The row and the cell showing column `c` of this line.
        let cell = |c: usize| {
            let found = group
                .iter()
                .enumerate()
                .find(|(_, r)| c >= r.from && c < if r.last { r.from + width } else { r.to });
            found.map(|(part, r)| (area.x + gutter + (c - r.from) as u16, top + part as u16, r))
        };
        // After the text: a selected line break, or a token missing at the end.
        if start + idx == doc.line_end(line)
            && let Some((x, y, _)) = cell(col)
        {
            let mut style = base;
            if selected(idx) {
                style = style.patch(theme.selection);
            }
            buf.set_stringn(x, y, " ", 1, underline(idx, style));
        }
        if Some(line) == cursor_line
            && let Some((x, y, row)) = cell(doc.visual_col(doc.cursor()))
        {
            cursor = Some(Position::new(x, y));
            if let Some(text) = app.suggestion() {
                let extra = text.lines().count().saturating_sub(1);
                let mut shown = text.lines().next().unwrap_or("").replace('\t', " ");
                if extra > 0 {
                    shown += &format!(" ⏎ +{extra}");
                }
                let room = row.from + width - doc.visual_col(doc.cursor());
                buf.set_stringn(x, y, shown, room, base.patch(theme.ghost));
            }
        }
    }
    cursor
}
