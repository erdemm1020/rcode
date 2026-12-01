//! Real terminal setup and event loop.
use super::{App, Message};
use crate::ui;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use std::io::{self, stdout};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

// Each command is sent separately: terminals lacking one must keep the others.
fn enable_extras(mouse: bool) {
    let _ = execute!(stdout(), EnableBracketedPaste);
    if mouse {
        let _ = execute!(stdout(), EnableMouseCapture);
    }
    // Lets the terminal report Ctrl+Shift+letter and friends, when it can.
    let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;
    let _ = execute!(stdout(), PushKeyboardEnhancementFlags(flags));
}

fn disable_extras() {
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

    let (sender, messages) = channel();
    app.attach(sender.clone());
    thread::spawn(move || read_input(sender));

    let mut ticked = Instant::now();
    while !app.should_quit() {
        terminal.draw(|frame| ui::draw(frame, &mut app))?;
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

/// Forwards terminal events; the thread ends with the program.
fn read_input(messages: Sender<Message>) {
    loop {
        let message = match event::read() {
            Ok(event) => Message::Input(event),
            Err(e) => Message::InputClosed(e),
        };
        let closed = matches!(message, Message::InputClosed(_));
        if messages.send(message).is_err() || closed {
            return;
        }
    }
}
