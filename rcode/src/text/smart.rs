//! Typing help: closing brackets and quotes, and indentation.
use super::Document;
use super::history::Kind;

/// How far back an opening bracket is looked for.
const SEARCH: usize = 100_000;
/// Characters before which a pair may be added.
const BEFORE: &str = ")]}>,;:.";

/// The typing habits of a language.
#[derive(Clone, Default)]
pub struct Rules {
    /// Opening and closing characters.
    pairs: Vec<(char, char)>,
    /// A line ending with one of these indents the next.
    indent_after: String,
    /// What starts a comment running to the end of the line.
    line_comment: Option<String>,
    pub auto_close: bool,
    pub auto_indent: bool,
    /// Tags of a page close themselves and indent.
    pub close_tags: bool,
    /// Those of HTML: some have no closing tag, and scripts hold no tags.
    pub html: bool,
}

impl Rules {
    /// `pairs` are two characters each; both helpers are on.
    pub fn new(pairs: &[&str], indent_after: &str, line_comment: Option<&str>) -> Self {
        let pair = |p: &&str| {
            let mut chars = p.chars();
            Some((chars.next()?, chars.next()?))
        };
        Self {
            pairs: pairs.iter().filter_map(pair).collect(),
            indent_after: indent_after.to_string(),
            line_comment: line_comment.map(str::to_string),
            auto_close: true,
            auto_indent: true,
            close_tags: false,
            html: false,
        }
    }

    fn closing(&self, open: char) -> Option<char> {
        self.pairs.iter().find(|p| p.0 == open).map(|p| p.1)
    }

    fn opening(&self, close: char) -> Option<char> {
        self.pairs.iter().find(|p| p.1 == close && p.0 != p.1).map(|p| p.0)
    }

    /// The last character of `line` that is neither blank nor in a comment.
    fn last_code_char(&self, line: &str) -> Option<char> {
        let (mut quote, mut last, mut escaped) = (None, None, false);
        for (at, c) in line.char_indices() {
            if let Some(open) = quote {
                if c == open && !escaped {
                    (quote, last) = (None, Some(c));
                }
                escaped = c == '\\' && !escaped;
                continue;
            }
            if self.line_comment.as_deref().is_some_and(|m| line[at..].starts_with(m)) {
                break;
            }
            if self.pairs.contains(&(c, c)) {
                quote = Some(c);
            } else if !c.is_whitespace() {
                last = Some(c);
            }
        }
        last
    }
}

fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

impl Document {
    fn char_at(&self, pos: usize) -> Option<char> {
        (pos < self.rope.len_chars()).then(|| self.rope.char(pos))
    }

    /// The text of the line before `pos`.
    fn before(&self, pos: usize) -> String {
        self.rope.slice(self.line_start(self.line_of(pos))..pos).to_string()
    }

    fn indentation(&self, line: usize) -> String {
        let start = self.line_start(line);
        self.rope.chars_at(start).take_while(|&c| blank(c)).collect()
    }

    /// True when a pair should be added at `pos`.
    fn wants_pair(&self, pos: usize, open: char, close: char) -> bool {
        let free = self.char_at(pos).is_none_or(|c| c.is_whitespace() || BEFORE.contains(c));
        if open != close {
            return free;
        }
        // A quote after a word is an apostrophe; after an odd number of the same
        // quote, it closes the string.
        let before = self.before(pos);
        let previous = before.chars().next_back();
        let in_word = previous.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == open);
        free && !in_word && before.matches(open).count().is_multiple_of(2)
    }

    /// A character typed by hand.
    pub fn type_char(&mut self, c: char) {
        if self.read_only || !self.rules.auto_close && !self.rules.auto_indent {
            return self.insert_char(c);
        }
        let closing = self.rules.closing(c).filter(|_| self.rules.auto_close);
        if let Some(range) = self.selection() {
            let Some(close) = closing else { return self.insert_char(c) };
            let inside = self.rope.slice(range.clone()).to_string();
            let length = inside.chars().count();
            let change = self.apply(range.clone(), &format!("{c}{inside}{close}"));
            let selection = (range.start + 1, range.start + 1 + length);
            return self.commit(Kind::Other, vec![change], selection);
        }
        let at = self.cursor();
        // Step over a closing character the editor added.
        if self.char_at(at) == Some(c)
            && let Some(index) = self.added.iter().position(|&p| p == at)
        {
            self.added.swap_remove(index);
            return self.set_cursor(at + 1, false);
        }
        if let Some(close) = closing
            && self.wants_pair(at, c, close)
        {
            self.history.break_group();
            let change = self.apply(at..at, &format!("{c}{close}"));
            self.commit(Kind::Typing, vec![change], (at + 1, at + 1));
            self.added.push(at + 1);
            return;
        }
        if c == '>' && self.rules.close_tags && self.rules.auto_close && self.close_tag() {
            return;
        }
        if self.rules.auto_indent && self.align_closing(c) {
            return;
        }
        self.insert_char(c);
    }

    /// A closing bracket starting a line takes the indentation of its opening.
    fn align_closing(&mut self, close: char) -> bool {
        let Some(open) = self.rules.opening(close) else { return false };
        let at = self.cursor();
        let before = self.before(at);
        if !self.rules.indent_after.contains(open) || !before.chars().all(blank) {
            return false;
        }
        let mut depth = 0;
        let mut chars = self.rope.chars_at(at);
        let mut position = at;
        while position > at.saturating_sub(SEARCH) {
            let Some(c) = chars.prev() else { break };
            position -= 1;
            if c == close {
                depth += 1;
            } else if c == open {
                if depth == 0 {
                    let indent = self.indentation(self.line_of(position));
                    let start = at - before.chars().count();
                    self.replace_range(start..at, &format!("{indent}{close}"));
                    return true;
                }
                depth -= 1;
            }
        }
        false
    }

    /// Enter: the new line takes the indentation, one level more after an
    /// opening bracket.
    pub fn newline(&mut self) {
        let range = self.selection().unwrap_or(self.cursor()..self.cursor());
        let before = self.before(range.start);
        let indent: String = before.chars().take_while(|&c| blank(c)).collect();
        let ending = self.line_ending.as_str();
        let mut text = format!("{ending}{indent}");
        let mut after = text.chars().count();
        let opener = self
            .rules
            .last_code_char(&before)
            .filter(|&c| self.rules.auto_indent && self.rules.indent_after.contains(c));
        let tag = self.rules.close_tags && self.rules.auto_indent;
        let tag = tag && self.after_open_tag(range.start);
        if opener.is_some() || tag {
            match self.insert_spaces {
                true => text.push_str(&" ".repeat(self.tab_width)),
                false => text.push('\t'),
            }
            after = text.chars().count();
            // Between a pair of brackets or tags, the closing one gets its own line.
            let close = opener.and_then(|o| self.rules.closing(o));
            let bracket = close.is_some() && self.char_at(range.end) == close;
            if bracket || tag && self.before_close_tag(range.end) {
                text.push_str(&format!("{ending}{indent}"));
            }
        }
        let cursor = range.start + after;
        let change = self.apply(range, &text);
        self.commit(Kind::Other, vec![change], (cursor, cursor));
    }

    /// True when the cursor sits inside an empty pair the editor added.
    pub(super) fn in_added_pair(&self) -> bool {
        let at = self.cursor();
        let pair = at.checked_sub(1).and_then(|p| self.rules.closing(self.rope.char(p)));
        pair.is_some() && self.char_at(at) == pair && self.added.contains(&at)
    }
}
