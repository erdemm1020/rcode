//! Real terminal setup and event loop.
use super::{App, Message};
use crate::{images, ui};
use ratatui::crossterm::cursor::SetCursorStyle;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{Clear, ClearType};
use std::io::{self, stdout};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

// Each command is sent separately: terminals lacking one must keep the others.
fn enable_extras(mouse: bool) {
    let _ = execute!(stdout(), EnableBracketedPaste);
    if mouse {
        let _ = execute!(stdout(), EnableMouseCapture);
    }
    // Lets the terminal report Ctrl+Shift+letter, Command and friends, when it can.
    let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;
    let _ = execute!(stdout(), PushKeyboardEnhancementFlags(flags));
}

fn disable_extras() {
    let _ = execute!(stdout(), SetCursorStyle::DefaultUserShape);
    let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    let _ = execute!(stdout(), DisableMouseCapture);
    let _ = execute!(stdout(), DisableBracketedPaste);
}

/// Longest time spent applying messages between two redraws.
const FRAME: Duration = Duration::from_millis(16);
/// How often the disk is looked at.
const TICK: Duration = Duration::from_secs(1);

/// Restores the terminal however `run` ends.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        disable_extras();
        ratatui::restore();
    }
}

pub fn run(mut app: App) -> io::Result<()> {
    let mut terminal = ratatui::try_init()?;
    let _restore = Restore;
    // ratatui's panic hook restores the screen; undo our additions first.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        disable_extras();
        hook(info);
    }));
    enable_extras(app.config().editor.mouse);

    // Asked before the input thread reads the terminal. Only a terminal speaking
    // this protocol can report Command.
    #[cfg(target_os = "macos")]
    app.set_command_key(matches!(
        ratatui::crossterm::terminal::supports_keyboard_enhancement(),
        Ok(true)
    ));

    let (sender, messages) = channel();
    app.attach(sender.clone());
    let gate = Arc::new(Gate::default());
    let reader = gate.clone();
    thread::spawn(move || read_input(sender, &reader));

    let mut ticked = Instant::now();
    let mut shape = None;
    let mut mouse = app.config().editor.mouse;
    while !app.should_quit() {
        terminal.draw(|frame| ui::draw(frame, &mut app))?;
        if app.config().editor.mouse != mouse {
            mouse = app.config().editor.mouse;
            let _ = match mouse {
                true => execute!(stdout(), EnableMouseCapture),
                false => execute!(stdout(), DisableMouseCapture),
            };
        }
        // With Vim, the shape of the cursor tells the mode.
        let wanted = app.vim_mode().map(|_| app.block_cursor());
        if wanted != shape {
            shape = wanted;
            let style = match wanted {
                Some(true) => SetCursorStyle::SteadyBlock,
                Some(false) => SetCursorStyle::SteadyBar,
                None => SetCursorStyle::DefaultUserShape,
            };
            let _ = execute!(stdout(), style);
        }
        // Only the first picture is worth questioning the terminal.
        if app.needs_picker() {
            let setting = app.config().images.protocol.clone();
            app.set_picker(gate.alone(|| images::detect(&setting)));
        }
        if app.take_redraw() {
            // Not `Terminal::clear`: it asks the terminal where the cursor is, and
            // the answer would be taken by the input thread.
            execute!(stdout(), Clear(ClearType::All))?;
            terminal.swap_buffers();
            continue;
        }
        if ticked.elapsed() >= TICK {
            ticked = Instant::now();
            if app.tick() {
                continue;
            }
        }
        // The app keeps a sender, so only the timeout can end the wait.
        let Ok(mut message) = messages.recv_timeout(TICK.saturating_sub(ticked.elapsed())) else {
            continue;
        };
        // Apply what is already queued before redrawing, but never for long: a
        // chatty program must not freeze the screen.
        let batch = Instant::now();
        loop {
            if let Message::InputClosed(e) = message {
                return Err(e);
            }
            app.receive(message);
            match messages.try_recv() {
                Ok(next) if !app.should_quit() => message = next,
                _ => break,
            }
            if batch.elapsed() > FRAME {
                app.receive(message);
                break;
            }
        }
    }
    app.shutdown();
    Ok(())
}

/// How long the input thread waits for an event before checking the gate.
const PATIENCE: Duration = Duration::from_millis(50);

/// Lets the main thread read the terminal by itself for a moment.
#[derive(Default)]
struct Gate {
    closed: AtomicBool,
    /// The input thread has seen the gate closed.
    waiting: AtomicBool,
}

impl Gate {
    /// Runs `task` while the input thread reads nothing.
    fn alone<T>(&self, task: impl FnOnce() -> T) -> T {
        self.waiting.store(false, Ordering::SeqCst);
        self.closed.store(true, Ordering::SeqCst);
        let asked = Instant::now();
        while !self.waiting.load(Ordering::SeqCst) && asked.elapsed() < 10 * PATIENCE {
            thread::sleep(Duration::from_millis(1));
        }
        let result = task();
        self.closed.store(false, Ordering::SeqCst);
        result
    }
}

/// Forwards terminal events; the thread ends with the program.
fn read_input(messages: Sender<Message>, gate: &Gate) {
    loop {
        if gate.closed.load(Ordering::SeqCst) {
            gate.waiting.store(true, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(1));
            continue;
        }
        let message =
            match event::poll(PATIENCE).and_then(|ready| ready.then(event::read).transpose()) {
                Ok(Some(event)) => Message::Input(event),
                Ok(None) => continue,
                Err(e) => Message::InputClosed(e),
            };
        let closed = matches!(message, Message::InputClosed(_));
        if messages.send(message).is_err() || closed {
            return;
        }
    }
}
