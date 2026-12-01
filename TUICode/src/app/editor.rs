//! Actions on the text of the focused document.
use super::App;
use crate::action::Action;

impl App {
    pub(super) fn edit(&mut self, action: Action) {
        use Action::*;
        self.view.follow = true;
        if self.workspace.doc().is_read_only()
            && matches!(
                action,
                InsertChar(_)
                    | InsertText(_)
                    | Newline
                    | Backspace
                    | Delete
                    | DeleteWordLeft
                    | DeleteWordRight
                    | Indent
                    | Outdent
                    | Undo
                    | Redo
                    | Cut
                    | Paste
            )
        {
            return self.notify("Document en lecture seule");
        }
        if let Some(controls) = self.vim.as_mut() {
            controls.vim.inserted(&action);
        }
        let doc = self.workspace.doc_mut();
        // What completion needs to know once the text has changed.
        let (typed, erased) = match action {
            InsertChar(c) => (Some(c), false),
            ref other => (None, *other == Backspace),
        };
        match action {
            Move(m) => doc.move_cursor(m, false),
            Select(m) => doc.move_cursor(m, true),
            InsertChar(c) => doc.type_char(c),
            InsertText(text) => doc.insert_text(&text),
            Newline => doc.newline(),
            Backspace => doc.backspace(),
            Delete => doc.delete_forward(),
            DeleteWordLeft => doc.delete_word_left(),
            DeleteWordRight => doc.delete_word_right(),
            Indent => doc.indent(),
            Outdent => doc.outdent(),
            Undo => {
                if !doc.undo() {
                    self.notify("Rien à annuler");
                }
            }
            Redo => {
                if !doc.redo() {
                    self.notify("Rien à rétablir");
                }
            }
            Copy => self.clipboard.set(&doc.copy_text()),
            Cut => {
                let text = doc.cut();
                self.clipboard.set(&text);
            }
            Paste => {
                let text = self.clipboard.get();
                if !text.is_empty() {
                    doc.insert_text(&text);
                }
            }
            SelectAll => doc.select_all(),
            Cancel => doc.set_cursor(doc.cursor(), false),
            PlaceCursor { pos, extend } => doc.set_cursor(pos, extend),
            SelectWord(pos) => doc.select_word(pos),
            SelectLine(pos) => doc.select_line(pos),
            // Handled elsewhere, or only meaningful inside an input.
            _ => {}
        }
        if let Some(c) = typed {
            self.typed(c);
        } else if erased {
            self.erased();
        }
    }
}
