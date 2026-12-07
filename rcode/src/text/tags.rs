//! Tags of a page: closing them while typing.
use super::Document;
use super::history::Kind;

/// How far back a tag, or the script holding the cursor, is looked for.
const SEARCH: usize = 100_000;
/// Elements without a closing tag.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr", "param",
];

/// The name of the opening tag that a `>` written after `text` would end.
/// `html`: the exceptions of a page apply, which other XML does not have.
fn open_tag(text: &str, html: bool) -> Option<&str> {
    let start = text.rfind('<')?;
    let tag = &text[start + 1..];
    if !tag.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut quote = None;
    for c in tag.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return None,
            None => {}
        }
    }
    let named = |c: char| c.is_ascii_alphanumeric() || "-:._".contains(c);
    let name = &tag[..tag.find(|c| !named(c)).unwrap_or(tag.len())];
    let void = html && VOID.iter().any(|v| v.eq_ignore_ascii_case(name));
    if quote.is_some() || void || tag.trim_end().ends_with('/') {
        return None;
    }
    if !html {
        return Some(name);
    }
    // Inside a script or a style, `<` compares.
    let before = text[..start].to_ascii_lowercase();
    let inside = |element: &str| {
        let opened = before.rfind(&format!("<{element}"));
        opened.is_some_and(|o| before.rfind(&format!("</{element}")).is_none_or(|c| c < o))
    };
    (!inside("script") && !inside("style")).then_some(name)
}

impl Document {
    fn text_before(&self, pos: usize) -> String {
        self.rope.slice(pos.saturating_sub(SEARCH)..pos).to_string()
    }

    /// `>` ending an opening tag: its closing tag follows the cursor.
    pub(super) fn close_tag(&mut self) -> bool {
        let at = self.cursor();
        let Some(name) = open_tag(&self.text_before(at), self.rules.html).map(str::to_string)
        else {
            return false;
        };
        self.history.break_group();
        let change = self.apply(at..at, &format!("></{name}>"));
        self.commit(Kind::Typing, vec![change], (at + 1, at + 1));
        true
    }

    /// True when the text before `pos` ends with an opening tag.
    pub(super) fn after_open_tag(&self, pos: usize) -> bool {
        let before = self.text_before(pos);
        before
            .trim_end()
            .strip_suffix('>')
            .is_some_and(|tag| open_tag(tag, self.rules.html).is_some())
    }

    /// True when a closing tag starts at `pos`.
    pub(super) fn before_close_tag(&self, pos: usize) -> bool {
        let mut chars = self.rope.chars_at(pos);
        chars.next() == Some('<') && chars.next() == Some('/')
    }
}
