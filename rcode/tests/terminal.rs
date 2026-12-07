//! Encoding of input, the emulated screen, and the pseudo-terminal.
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind as K,
};
use rcode::terminal::{Screen, encode_key, encode_mouse, encode_paste};
use vt100::{MouseProtocolEncoding as Enc, MouseProtocolMode as Mode};

fn key(code: KeyCode, mods: M) -> Vec<u8> {
    encode_key(KeyEvent::new(code, mods), false)
}

#[test]
fn characters_and_control_keys() {
    use KeyCode::Char;
    assert_eq!(key(Char('é'), M::NONE), "é".as_bytes());
    assert_eq!(key(Char('A'), M::SHIFT), b"A");
    assert_eq!(key(Char('c'), M::CONTROL), [3]);
    assert_eq!(key(Char('Z'), M::CONTROL | M::SHIFT), [26]);
    assert_eq!(key(Char(' '), M::CONTROL), [0]);
    assert_eq!(key(Char('\\'), M::CONTROL), [28]);
    assert_eq!(key(Char('b'), M::ALT), b"\x1bb");
    // AltGr on Windows arrives as Ctrl+Alt: the symbol itself is meant.
    assert_eq!(key(Char('{'), M::CONTROL | M::ALT), b"{");
}

#[test]
fn special_keys() {
    use KeyCode::*;
    assert_eq!(key(Enter, M::NONE), b"\r");
    assert_eq!(key(Backspace, M::NONE), [0x7f]);
    assert_eq!(key(Backspace, M::ALT), [0x1b, 0x7f]);
    assert_eq!(key(Tab, M::NONE), b"\t");
    assert_eq!(key(BackTab, M::SHIFT), b"\x1b[Z");
    assert_eq!(key(Esc, M::NONE), [0x1b]);
    assert_eq!(key(Up, M::NONE), b"\x1b[A");
    assert_eq!(encode_key(KeyEvent::new(Up, M::NONE), true), b"\x1bOA");
    assert_eq!(key(Left, M::CONTROL), b"\x1b[1;5D");
    assert_eq!(key(Home, M::NONE), b"\x1b[H");
    assert_eq!(key(Delete, M::NONE), b"\x1b[3~");
    assert_eq!(key(PageDown, M::CONTROL), b"\x1b[6;5~");
    assert_eq!(key(F(1), M::NONE), b"\x1bOP");
    assert_eq!(key(F(5), M::NONE), b"\x1b[15~");
    assert_eq!(key(F(12), M::SHIFT), b"\x1b[24;2~");
}

#[test]
fn pasted_text_cannot_escape_the_paste() {
    assert_eq!(encode_paste("a\r\nb\nc", false), b"a\rb\rc");
    assert_eq!(encode_paste("x\n", true), b"\x1b[200~x\r\x1b[201~");
    // A hidden end marker must not turn the rest into typed commands.
    let sneaky = encode_paste("a\x1b[20\x1b[201~1~rm\n", true);
    assert_eq!(sneaky.windows(6).filter(|w| w == b"\x1b[201~").count(), 1);
    assert!(sneaky.ends_with(b"\x1b[201~"));
}

#[test]
fn mouse_events_are_reported_as_the_program_asked() {
    let event = |kind| MouseEvent { kind, column: 4, row: 2, modifiers: M::NONE };
    let press = event(K::Down(MouseButton::Left));
    let sgr = |kind, mode| encode_mouse(event(kind), mode, Enc::Sgr);
    assert_eq!(encode_mouse(press, Mode::None, Enc::Sgr), None);
    assert_eq!(sgr(press.kind, Mode::PressRelease).unwrap(), b"\x1b[<0;5;3M");
    assert_eq!(sgr(K::Up(MouseButton::Left), Mode::PressRelease).unwrap(), b"\x1b[<0;5;3m");
    assert_eq!(sgr(K::Up(MouseButton::Left), Mode::Press), None);
    assert_eq!(sgr(K::ScrollDown, Mode::PressRelease).unwrap(), b"\x1b[<65;5;3M");
    assert_eq!(sgr(K::Drag(MouseButton::Left), Mode::PressRelease), None);
    assert_eq!(sgr(K::Drag(MouseButton::Left), Mode::ButtonMotion).unwrap(), b"\x1b[<32;5;3M");
    let old = encode_mouse(press, Mode::PressRelease, Enc::Default).unwrap();
    assert_eq!(old, [0x1b, b'[', b'M', 32, 37, 35]);
    let far = MouseEvent { column: 300, ..press };
    assert_eq!(encode_mouse(far, Mode::PressRelease, Enc::Default), None);
}

#[test]
fn the_screen_answers_the_questions_programs_ask() {
    let mut screen = Screen::new(10, 40);
    assert!(screen.feed(b"ab").is_empty());
    assert_eq!(screen.feed(b"\x1b[6n"), b"\x1b[1;3R");
    assert_eq!(screen.feed(b"\x1b[5n"), b"\x1b[0n");
    assert_eq!(screen.feed(b"\x1b[c"), b"\x1b[?1;2c");
}

#[test]
fn history_can_be_scrolled_far_beyond_the_screen_height() {
    let mut screen = Screen::new(5, 20);
    for i in 0..100 {
        screen.feed(format!("line {i}\r\n").as_bytes());
    }
    screen.scroll(50);
    assert_eq!(screen.vt().scrollback(), 50);
    let (top, _) = (screen.row_text(0), screen.row_text(4));
    assert_eq!(top, "line 46");
    screen.scroll(10_000);
    assert_eq!(screen.row_text(0), "line 0");
    screen.scroll(-10_000);
    assert_eq!(screen.vt().scrollback(), 0);
    screen.resize(0, 0); // clamped, never a panic
    screen.feed(b"x\x1b[10;10Hy\r\n");
}

#[test]
fn a_selection_gives_its_text() {
    let mut screen = Screen::new(5, 20);
    screen.feed("hello wide 日本\r\nsecond line".as_bytes());
    assert_eq!(screen.selected_text(), None);
    screen.select_start(0, 6);
    assert_eq!(screen.selected_text(), None, "a click selects nothing");
    screen.select_to(1, 5);
    assert_eq!(screen.selected_text().unwrap(), "wide 日本\nsecond");
    assert!(screen.is_selected(0, 19) && screen.is_selected(1, 0) && !screen.is_selected(1, 6));
    // Backwards works too.
    screen.select_start(1, 5);
    screen.select_to(0, 6);
    assert_eq!(screen.selected_text().unwrap(), "wide 日本\nsecond");
    screen.scroll(1);
    screen.scroll(-1);
}

#[cfg(unix)]
mod pty {
    use rcode::terminal::{Pty, Shell, Signal};
    use std::path::Path;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::{Duration, Instant};

    fn start(args: &[&str]) -> (Pty, Receiver<Signal>) {
        let args = args.iter().map(|a| a.to_string()).collect();
        let shell = Shell { program: "/bin/sh".into(), args, without: &[] };
        let (sender, signals) = channel();
        let pty = Pty::spawn(&shell, Path::new("/"), 24, 80, move |s| {
            let _ = sender.send(s);
        });
        (pty.unwrap(), signals)
    }

    /// Reads until `done` holds on everything received so far.
    fn read(pty: &Pty, signals: &Receiver<Signal>, done: impl Fn(&str, Option<u32>) -> bool) {
        let (mut text, mut exit) = (String::new(), None);
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(&text, exit) {
            assert!(Instant::now() < deadline, "timeout: {text:?} {exit:?}");
            match signals.recv_timeout(Duration::from_millis(50)) {
                Ok(Signal::Exited(code)) => exit = Some(code),
                Ok(Signal::Output) | Err(_) => {}
            }
            text += &String::from_utf8_lossy(&pty.take_output());
        }
    }

    #[test]
    fn output_and_exit_status_come_back() {
        let (pty, signals) = start(&["-c", "pwd; exit 3"]);
        read(&pty, &signals, |text, exit| text.contains("/\r\n") && exit == Some(3));
    }

    #[test]
    fn input_reaches_the_program_and_it_sees_the_size() {
        let (pty, signals) = start(&[]);
        pty.write(b"stty size; echo $TERM\r");
        // Up to the next prompt: bash may restore the old size if it changes while
        // a command is being finished.
        read(&pty, &signals, |t, _| {
            let after = t.split_once("xterm-256color\r\n");
            t.contains("24 80") && after.is_some_and(|(_, prompt)| prompt.ends_with("$ "))
        });
        pty.resize(10, 33);
        pty.write(b"stty size\r");
        read(&pty, &signals, |t, _| t.contains("10 33"));
    }

    #[test]
    fn a_flood_waits_for_the_editor_instead_of_filling_memory() {
        let (pty, signals) = start(&["-c", "yes"]);
        std::thread::sleep(Duration::from_millis(300));
        let first = pty.take_output();
        assert!(!first.is_empty() && first.len() <= 128 * 1024, "{}", first.len());
        // One signal for the whole backlog, then more once it was taken.
        assert!(signals.try_iter().count() <= 2);
        read(&pty, &signals, |t, _| t.len() > 200_000);
    }

    #[test]
    fn it_knows_when_a_command_is_running() {
        let (pty, signals) = start(&["-i"]);
        pty.write(b"echo ready\r");
        read(&pty, &signals, |t, _| t.contains("ready\r\n"));
        assert!(!pty.busy());
        pty.write(b"sleep 5\r");
        let deadline = Instant::now() + Duration::from_secs(5);
        while !pty.busy() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn dropping_it_ends_the_program() {
        let (pty, signals) = start(&["-c", "sleep 60"]);
        drop(pty);
        loop {
            match signals.recv_timeout(Duration::from_secs(5)) {
                Ok(Signal::Exited(_)) => break,
                Ok(Signal::Output) => {}
                Err(e) => panic!("the program did not end: {e}"),
            }
        }
    }

    #[test]
    fn a_missing_shell_is_an_error() {
        let shell = Shell { program: "/no/such/shell".into(), args: vec![], without: &[] };
        assert!(Pty::spawn(&shell, Path::new("/"), 24, 80, |_| {}).is_err());
    }
}
