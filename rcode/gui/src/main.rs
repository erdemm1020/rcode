//! `rcode-gui`: the editor of `rcode` in a window of its own.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod chrome;
mod colors;
mod events;
mod fonts;
mod grid;
mod input;
#[cfg(target_os = "macos")]
mod mac;
mod motion;
mod paint;
mod popups;
mod system;
mod text;
mod view;
mod windows;

use gpui::{
    AppContext, Bounds, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    Styled, TitlebarOptions, WindowBounds, WindowOptions, canvas, div, point, px, size,
};
use rcode::action::Action;
use rcode::config;
use rcode::launch;
use std::process::ExitCode;
use std::sync::mpsc;
use system::Request;
use view::Editor;

impl Render for Editor {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let editor = cx.entity();
        let focus = self.focus.clone();
        let surface = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let input = gpui::ElementInputHandler::new(bounds, editor.clone());
                window.handle_input(&focus, input, cx);
                editor.update(cx, |editor, cx| editor.paint(window, cx));
            },
        );
        let mut root = div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll(cx.listener(Self::scroll))
            .on_drop(cx.listener(Self::dropped))
            .child(surface.size_full());
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            root = root
                .on_mouse_down(button, cx.listener(Self::mouse_down))
                .on_mouse_up(button, cx.listener(Self::mouse_up))
                .on_mouse_up_out(button, cx.listener(Self::mouse_up));
        }
        root
    }
}

fn options(cx: &gpui::App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1100.0), px(720.0)), cx);
    // macOS: the title bar takes the colours of the theme, under its buttons.
    let titlebar = TitlebarOptions {
        title: Some("rcode".into()),
        appears_transparent: cfg!(target_os = "macos"),
        traffic_light_position: Some(point(px(10.0), px(8.0))),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(titlebar),
        window_min_size: Some(size(px(480.0), px(300.0))),
        app_id: Some("rcode".into()),
        ..Default::default()
    }
}

fn main() -> ExitCode {
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut cli = match launch::arguments("rcode-gui") {
        Ok(cli) => cli,
        Err(code) => return code,
    };
    // Started from the Dock: the shell's settings and the last folder.
    #[cfg(target_os = "macos")]
    mac::prepare(&mut cli);
    let mut app = launch::app(&cli, config::default_path().as_deref());
    app.in_window(cfg!(target_os = "macos"));
    let (sender, received) = mpsc::channel();
    app.attach(sender);
    // The editor's threads speak through a standard channel; a thread passes it
    // on to the window, sleeping while nothing comes.
    let (wake, messages) = futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        received.into_iter().try_for_each(|message| wake.unbounded_send(message).ok())
    });

    let (ask, requests) = futures::channel::mpsc::unbounded();
    let application = gpui_platform::application();
    let open = ask.clone();
    application.on_open_urls(move |urls| {
        let _ = open.unbounded_send(Request::Open(urls));
    });
    #[cfg(target_os = "macos")]
    mac::guard_quit(ask);
    application.run(move |cx| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let opened = cx.open_window(options(cx), |window, cx| {
            let editor = cx.new(|cx| Editor::new(app, messages, window, cx));
            let focus = editor.read(cx).focus.clone();
            window.focus(&focus, cx);
            // Closing asks first, as quitting does, when something would be lost.
            let closing = editor.clone();
            window.on_window_should_close(cx, move |_, cx| {
                closing.update(cx, |editor, cx| {
                    editor.app.dispatch(Action::Quit);
                    let quit = editor.app.should_quit();
                    if quit {
                        editor.app.shutdown();
                    }
                    cx.notify();
                    quit
                })
            });
            editor.update(cx, |editor, cx| editor.listen(requests, cx));
            #[cfg(target_os = "macos")]
            mac::menus(&editor, cx);
            editor
        });
        if let Err(e) = opened {
            eprintln!("rcode-gui : impossible d'ouvrir une fenêtre : {e}");
            cx.quit();
        }
        cx.activate(true);
    });
    ExitCode::SUCCESS
}
