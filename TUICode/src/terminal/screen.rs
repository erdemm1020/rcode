//! What the program has drawn, its history and the mouse selection.
use vt100::{Callbacks, Parser};

/// Lines of history kept.
const HISTORY: usize = 5000;
/// Smaller screens upset the emulator.
const MIN_SIZE: u16 = 2;

/// Answers owed to the program.
#[derive(Default)]
struct Replies(Vec<u8>);

impl Callbacks for Replies {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        first: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        command: char,
    ) {
        let parameter = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (first, command, parameter) {
            // Where is the cursor? Windows waits for this answer to start.
            (None, 'n', 6) => {
                let (row, col) = screen.cursor_position();
                self.0.extend(format!("\x1b[{};{}R", row + 1, col + 1).into_bytes());
            }
            (None, 'n', 5) => self.0.extend(b"\x1b[0n"),
            // What are you? A VT100 with advanced video.
            (None, 'c', 0) => self.0.extend(b"\x1b[?1;2c"),
            (Some(b'>'), 'c', 0) => self.0.extend(b"\x1b[>0;0;0c"),
            _ => {}
        }
    }
}

/// `(row, column)` on the visible screen.
type Cell = (u16, u16);

pub struct Screen {
    parser: Parser<Replies>,
    /// Where the button went down, and where the pointer is.
    selection: Option<(Cell, Option<Cell>)>,
}

fn size(value: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(value.max(MIN_SIZE)).unwrap_or(std::num::NonZeroU16::MIN)
}

impl Screen {
    pub fn new(rows: u16, cols: u16) -> Self {
        let parser =
            Parser::new_with_callbacks(size(rows), size(cols), HISTORY, Replies::default());
        Self { parser, selection: None }
    }

    /// Interprets output of the program; returns what must be sent back to it.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.parser.process(bytes);
        std::mem::take(&mut self.parser.callbacks_mut().0)
    }

    pub fn vt(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        self.parser.screen_mut().set_size(size(rows), size(cols));
        self.selection = None;
    }

    /// Moves `delta` lines back into the history (negative: towards the end).
    pub fn scroll(&mut self, delta: isize) {
        let offset = self.vt().scrollback().saturating_add_signed(delta);
        self.parser.screen_mut().set_scrollback(offset);
        self.selection = None;
    }

    pub fn scroll_to_bottom(&mut self) {
        self.parser.screen_mut().set_scrollback(0);
    }

    /// The visible text of a row.
    pub fn row_text(&self, row: u16) -> String {
        let (_, cols) = self.vt().size();
        let text = self.vt().rows(0, cols.get()).nth(usize::from(row));
        text.unwrap_or_default().trim_end().to_string()
    }

    pub fn select_start(&mut self, row: u16, col: u16) {
        self.selection = Some(((row, col), None));
    }

    pub fn select_to(&mut self, row: u16, col: u16) {
        if let Some(selection) = self.selection.as_mut() {
            selection.1 = Some((row, col));
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// First and last selected cells, in reading order.
    fn selected_range(&self) -> Option<(Cell, Cell)> {
        let (a, b) = self.selection.and_then(|(a, b)| Some((a, b?)))?;
        Some((a.min(b), a.max(b)))
    }

    pub fn is_selected(&self, row: u16, col: u16) -> bool {
        self.selected_range().is_some_and(|(from, to)| (from..=to).contains(&(row, col)))
    }

    pub fn selected_text(&self) -> Option<String> {
        let (from, to) = self.selected_range()?;
        let (rows, cols) = self.vt().size();
        let mut text = String::new();
        for row in from.0..=to.0.min(rows.get() - 1) {
            let start = if row == from.0 { from.1 } else { 0 };
            let end = if row == to.0 { to.1 } else { cols.get() - 1 };
            let mut line = String::new();
            for col in start..=end.min(cols.get() - 1) {
                let Some(cell) = self.vt().cell(row, col) else { continue };
                if !cell.is_wide_continuation() {
                    let contents = cell.contents();
                    line.push_str(if contents.is_empty() { " " } else { contents });
                }
            }
            // A line broken only by the width of the screen stays whole.
            if row == to.0 {
                text.push_str(line.trim_end());
            } else if self.vt().row_wrapped(row) {
                text.push_str(&line);
            } else {
                text.push_str(line.trim_end());
                text.push('\n');
            }
        }
        Some(text)
    }
}
