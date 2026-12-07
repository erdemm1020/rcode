//! The window: its state, and one frame from top to bottom.
use crate::colors::Ink;
use crate::grid::{self, Grid};
use crate::input::Wheel;
use crate::motion::{Fade, Glide};
use crate::paint::{Area, Fonts, Painter};
use crate::{chrome, fonts, popups, text, windows};
use gpui::{Context, CursorStyle, FocusHandle, Window};
use ratatui::{Terminal, backend::TestBackend, layout::Position};
use rcode::app::{App, Message};
use rcode::ui;
use std::time::{Duration, Instant};

/// Height of the title bar the window draws on macOS.
const TITLE: f32 = if cfg!(target_os = "macos") { 28.0 } else { 0.0 };
/// Longest time spent applying messages between two frames.
const FRAME: Duration = Duration::from_millis(16);
const TICK: Duration = Duration::from_secs(1);

pub struct Editor {
    pub app: App,
    /// The editor draws its text here, off screen.
    surface: Terminal<TestBackend>,
    pub focus: FocusHandle,
    fonts: Fonts,
    /// The font and size the settings asked for when `fonts` was made.
    chosen: (String, u16),
    pub grid: Grid,
    /// Text being composed by the input method.
    pub marked: String,
    pub wheel: Wheel,
    /// The cell under the pointer.
    pub pointer: Option<(u16, u16)>,
    /// Where the caret was last painted, for the input method.
    pub caret: Option<Area>,
    glide: Glide,
    fade: Fade,
    title: String,
}

impl Editor {
    pub fn new(
        app: App,
        mut messages: futures::channel::mpsc::UnboundedReceiver<Message>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        use futures::{FutureExt, StreamExt};
        cx.spawn(async move |this, cx| {
            while let Some(message) = messages.next().await {
                let applied = this.update(cx, |this, cx| {
                    this.app.receive(message);
                    // Several at once make one frame, but never for long.
                    let start = Instant::now();
                    while start.elapsed() < FRAME {
                        let Some(Some(next)) = messages.next().now_or_never() else { break };
                        this.app.receive(next);
                    }
                    this.after(cx);
                });
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();
        // The disk is looked at every second; nothing is drawn unless it changed.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let ticked = this.update(cx, |this, cx| {
                    // A program started in the terminal may need guarding too.
                    #[cfg(target_os = "macos")]
                    crate::mac::set_safe(!this.app.would_lose());
                    if this.app.tick() {
                        this.after(cx);
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        })
        .detach();
        // Quitting from the system ends here too: the session is kept.
        cx.on_app_quit(|this, _| {
            this.app.shutdown();
            async {}
        })
        .detach();
        let chosen = app.config().gui.clone();
        let fonts = fonts::load(window, &chosen);
        let surface = match Terminal::new(TestBackend::new(1, 1)) {
            Ok(surface) => surface,
            // Drawing in memory cannot fail: the error type has no value.
            Err(never) => match never {},
        };
        Self {
            app,
            surface,
            focus: cx.focus_handle(),
            fonts,
            chosen: (chosen.font, chosen.font_size),
            grid: Grid::default(),
            marked: String::new(),
            wheel: Wheel::default(),
            pointer: None,
            caret: None,
            glide: Glide::default(),
            fade: Fade::default(),
            title: String::new(),
        }
    }

    /// After anything changed the editor.
    pub fn after(&mut self, cx: &mut Context<Self>) {
        let quit = self.app.should_quit();
        // The Dock asks without waiting for the window.
        #[cfg(target_os = "macos")]
        crate::mac::set_safe(quit || !self.app.would_lose());
        if quit {
            self.app.shutdown();
            cx.quit();
        }
        cx.notify();
    }

    fn measure(&mut self, window: &Window) {
        let config = &self.app.config().gui;
        if self.chosen.0 != config.font || self.chosen.1 != config.font_size {
            self.fonts = fonts::load(window, config);
            self.chosen = (config.font.clone(), config.font_size);
        }
        let system = window.text_system();
        let size = self.fonts.size;
        let font = system.resolve_font(&self.fonts.code);
        let cell = system.em_advance(font, gpui::px(size)).map_or(size * 0.6, f32::from);
        self.grid = Grid { cell, line: grid::line_height(size), top: TITLE };
    }

    /// `name — folder`, shown by the title bar and the system.
    fn retitle(&mut self, window: &mut Window) {
        let doc = self.app.doc();
        let name = ui::shared::name(doc);
        let folder = doc.path().and_then(|p| p.parent()?.file_name());
        let title = match folder {
            Some(folder) => format!("{name} — {}", folder.to_string_lossy()),
            None => name,
        };
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    pub fn paint(&mut self, window: &mut Window, cx: &mut gpui::App) {
        self.measure(window);
        self.retitle(window);
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        let grid = self.grid;
        let (columns, rows) = grid.size(width, height);
        self.surface.backend_mut().resize(columns, rows);
        let mut cursor = None;
        // Drawing in memory cannot fail.
        let _ = self.surface.draw(|frame| cursor = ui::draw_text(frame, &mut self.app));

        let app = &self.app;
        let animated = app.config().gui.animations;
        let now = Instant::now();
        let ink = Ink::of(app.theme());
        let whole = Area { x: 0.0, y: 0.0, w: width, h: height };
        let screen = app.screen();
        let buffer = self.surface.backend().buffer();
        let p = &mut Painter { window, cx, grid, ink, fonts: &self.fonts, alpha: 1.0 };
        p.fill(whole, ink.back);
        if grid.top > 0.0 {
            chrome::title(p, &self.title, width);
        }
        chrome::explorer(p, app, screen.explorer);
        for pane in &screen.panes {
            let focused = pane.pane == app.workspace().active_pane();
            chrome::tabs(p, app, pane, focused);
            text::cells(p, buffer, pane.text);
            chrome::picture(p, app, pane);
        }
        separators(p, app);
        chrome::terminal_bar(p, app);
        text::cells(p, buffer, screen.terminal);

        // The caret of the text, unless something else is being typed in.
        let covered = app.palette().is_some()
            || app.settings().is_some()
            || app.market().is_some()
            || app.git_panel().is_some()
            || app.menu().is_some();
        let typing = !covered && app.prompt().is_none() && !app.explorer_focused();
        let moving = match cursor.filter(|_| typing) {
            Some(Position { x, y }) => {
                let target = (grid.x(x), grid.y(y));
                if !animated {
                    self.glide.forget();
                }
                let ((x, y), moving) = self.glide.toward(target, now);
                let block = app.block_cursor() || app.terminal_focused();
                let shape = match block {
                    true => Area { x, y, w: grid.cell, h: grid.line },
                    false => Area { x: x - 1.0, y: y + 1.0, w: 2.0, h: grid.line - 2.0 },
                };
                let color = if block { ink.accent.opacity(0.45) } else { ink.accent };
                p.fill(shape, color);
                self.caret = Some(shape);
                if !self.marked.is_empty() {
                    composing(p, &self.marked, shape);
                }
                moving
            }
            None => {
                self.glide.forget();
                false
            }
        };
        chrome::status(p, app, rows, width, height);
        chrome::prompt(p, app, rows, width);

        let floating = covered || app.completion().is_some() || app.info().is_some();
        let level = self.fade.level(floating, now);
        let fading = floating && animated && level < 1.0;
        p.alpha = if animated { 0.35 + 0.65 * level } else { 1.0 };
        popups::completion(p, app);
        popups::info(p, app);
        popups::palette(p, app);
        windows::settings(p, app, whole);
        windows::market(p, app, whole);
        windows::git(p, app, ratatui::layout::Rect::new(0, 0, columns, rows), whole);
        popups::menu(p, app);

        window.set_window_cursor_style(pointer_shape(app, self.pointer));
        // Frames are only asked for while something moves.
        if moving || fading {
            window.request_animation_frame();
        }
    }
}

/// Thin lines between the explorer, the panes and the side terminal.
fn separators(p: &mut Painter, app: &App) {
    let screen = app.screen();
    let upright = screen
        .borders
        .iter()
        .filter(|b| b.axis == rcode::workspace::Axis::Row)
        .map(|b| b.rect)
        .chain([screen.explorer_edge, screen.terminal_edge]);
    for cells in upright.filter(|c| c.width > 0 && c.height > 0) {
        let area = p.area(cells);
        p.down(area.x + area.w / 2.0, area.y, area.h, p.ink.line);
    }
}

/// Dead keys and input methods: the text not yet written, at the caret.
fn composing(p: &mut Painter, marked: &str, caret: Area) {
    let columns = marked.chars().count() as f32;
    let area = Area { x: caret.x + 1.0, w: columns * p.grid.cell, h: p.grid.line, ..caret };
    p.fill(area, p.ink.back);
    p.code(marked, p.ink.text, area);
    p.across(area.x, area.bottom() - 2.0, area.w, p.ink.accent);
}

fn pointer_shape(app: &App, pointer: Option<(u16, u16)>) -> CursorStyle {
    let Some(at) = pointer.map(Position::from) else { return CursorStyle::Arrow };
    let screen = app.screen();
    let popup = [screen.palette, screen.menu, screen.completion, screen.info];
    let window = app.settings().is_some() || app.market().is_some() || app.git_panel().is_some();
    if window || popup.iter().any(|r| r.contains(at)) {
        CursorStyle::Arrow
    } else if screen.explorer_edge.contains(at) || screen.terminal_edge.contains(at) {
        CursorStyle::ResizeLeftRight
    } else if screen.terminal.contains(at) {
        CursorStyle::IBeam
    } else if screen.panes.iter().any(|pane| pane.text.contains(at)) {
        match app.link() {
            Some(_) => CursorStyle::PointingHand,
            None => CursorStyle::IBeam,
        }
    } else {
        CursorStyle::Arrow
    }
}
