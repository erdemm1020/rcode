//! Keyboard, input method, mouse and dropped files, given to the editor.
use crate::input::{self, Press};
use crate::view::Editor;
use gpui::{
    Bounds, Context, EntityInputHandler, ExternalPaths, KeyDownEvent, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    UTF16Selection, Window,
};
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton as Button, MouseEvent, MouseEventKind,
};
use rcode::action::Action;
use std::ops::Range;

/// Longer texts, from dictation or a character picker, are pasted.
const TYPED_AT_MOST: usize = 16;

fn button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Right => Some(Button::Right),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Navigate(_) => None,
    }
}

impl Editor {
    fn send(&mut self, event: Event, cx: &mut Context<Self>) {
        self.app.handle(event);
        self.after(cx);
    }

    pub fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // While composing, every key belongs to the input method.
        if !self.marked.is_empty() {
            return;
        }
        let stroke = &event.keystroke;
        let key = match input::press(&stroke.key, stroke.modifiers) {
            Press::Key(key) => key,
            Press::IfBound(key) if self.app.is_shortcut(key) => key,
            Press::Quit => {
                cx.stop_propagation();
                self.app.dispatch(Action::Quit);
                self.after(cx);
                return;
            }
            Press::IfBound(_) | Press::Text => return,
        };
        cx.stop_propagation();
        self.send(Event::Key(key), cx);
    }

    /// Text written by the keyboard or an input method.
    fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        if text.chars().count() > TYPED_AT_MOST {
            self.send(Event::Paste(text.to_string()), cx);
            return;
        }
        for c in text.chars() {
            let code = if c == '\n' { KeyCode::Enter } else { KeyCode::Char(c) };
            self.app.handle(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
        }
        self.after(cx);
    }

    fn cell(&self, at: Point<Pixels>) -> (u16, u16) {
        self.grid.cell_at(f32::from(at.x), f32::from(at.y))
    }

    fn mouse(
        &mut self,
        kind: MouseEventKind,
        at: (u16, u16),
        held: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let mut modifiers = input::modifiers(held);
        // Command+click follows a link, as Control does in a terminal.
        if modifiers.contains(KeyModifiers::SUPER) {
            modifiers.remove(KeyModifiers::SUPER);
            modifiers.insert(KeyModifiers::CONTROL);
        }
        let (column, row) = at;
        self.send(Event::Mouse(MouseEvent { kind, column, row, modifiers }), cx);
    }

    pub fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The title bar moves the window.
        if f32::from(event.position.y) < self.grid.top {
            match event.click_count {
                2 => window.titlebar_double_click(),
                _ => window.start_window_move(),
            }
            return;
        }
        let Some(button) = button(event.button) else { return };
        let at = self.cell(event.position);
        self.mouse(MouseEventKind::Down(button), at, event.modifiers, cx);
    }

    pub fn mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(button) = button(event.button) else { return };
        let at = self.cell(event.position);
        self.mouse(MouseEventKind::Up(button), at, event.modifiers, cx);
    }

    pub fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = self.cell(event.position);
        // Moving inside a cell changes nothing.
        if self.pointer == Some(at) {
            return;
        }
        self.pointer = Some(at);
        let kind = match event.pressed_button.and_then(button) {
            Some(button) => MouseEventKind::Drag(button),
            None => MouseEventKind::Moved,
        };
        self.mouse(kind, at, event.modifiers, cx);
    }

    pub fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = match event.delta {
            ScrollDelta::Pixels(by) => {
                (f32::from(by.x) / self.grid.cell, f32::from(by.y) / self.grid.line)
            }
            // A notch of a mouse wheel is three lines.
            ScrollDelta::Lines(by) => (by.x * 3.0, by.y * 3.0),
        };
        let (lines, cols) = self.wheel.add(x, y);
        let at = self.cell(event.position);
        let down = match lines > 0 {
            true => MouseEventKind::ScrollDown,
            false => MouseEventKind::ScrollUp,
        };
        let right = match cols > 0 {
            true => MouseEventKind::ScrollRight,
            false => MouseEventKind::ScrollLeft,
        };
        for _ in 0..lines.unsigned_abs() {
            self.mouse(down, at, event.modifiers, cx);
        }
        for _ in 0..cols.unsigned_abs() {
            self.mouse(right, at, Modifiers::default(), cx);
        }
    }

    pub fn dropped(&mut self, paths: &ExternalPaths, _: &mut Window, cx: &mut Context<Self>) {
        self.app.open_from_system(paths.paths());
        self.after(cx);
    }
}

/// Dead keys, accents and input methods. The editor holds the text itself: the
/// system is only told where the caret is.
impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let marked = std::mem::take(&mut self.marked);
        self.typed(&marked, cx);
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked.clear();
        self.typed(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.caret.map(|area| area.bounds())
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
