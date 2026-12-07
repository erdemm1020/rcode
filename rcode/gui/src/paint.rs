//! The few shapes everything is made of: rectangles, shadows and lines of text.
use crate::colors::Ink;
use crate::grid::Grid;
use gpui::{
    BorderStyle, Bounds, BoxShadow, ContentMask, Font, Hsla, Pixels, ShapedLine, SharedString,
    TextAlign, TextRun, Window, point, px, size,
};
use ratatui::layout::Rect;

pub struct Fonts {
    pub code: Font,
    pub ui: Font,
    /// A Nerd Font, when the system has one.
    pub icons: Option<Font>,
    /// Size of the code.
    pub size: f32,
}

impl Fonts {
    /// Lists, tabs and bars: system fonts look smaller than code fonts.
    fn interface(&self) -> f32 {
        self.size + 1.0
    }

    /// Icons of the explorer; tabs and lists have less room to give.
    fn symbol(&self) -> f32 {
        self.size + 5.0
    }
}

/// A rectangle in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn of(grid: &Grid, cells: Rect) -> Self {
        Self {
            x: grid.x(cells.x),
            y: grid.y(cells.y),
            w: f32::from(cells.width) * grid.cell,
            h: f32::from(cells.height) * grid.line,
        }
    }

    pub fn inset(self, x: f32, y: f32) -> Self {
        Self { x: self.x + x, y: self.y + y, w: self.w - 2.0 * x, h: self.h - 2.0 * y }
    }

    /// The row of height `line`, `index` rows below the top.
    pub fn row(self, index: u16, line: f32) -> Self {
        Self { y: self.y + f32::from(index) * line, h: line, ..self }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn bounds(self) -> Bounds<Pixels> {
        Bounds::new(point(px(self.x), px(self.y)), size(px(self.w), px(self.h)))
    }
}

pub struct Painter<'a> {
    pub window: &'a mut Window,
    pub cx: &'a mut gpui::App,
    pub grid: Grid,
    pub ink: Ink,
    pub fonts: &'a Fonts,
    /// Opacity of what is painted, below 1 while a popup appears.
    pub alpha: f32,
}

impl Painter<'_> {
    pub fn area(&self, cells: Rect) -> Area {
        Area::of(&self.grid, cells)
    }

    pub fn fill(&mut self, area: Area, color: Hsla) {
        self.window.paint_quad(gpui::fill(area.bounds(), color.opacity(self.alpha)));
    }

    pub fn round(&mut self, area: Area, radius: f32, color: Hsla) {
        let quad = gpui::fill(area.bounds(), color.opacity(self.alpha)).corner_radii(px(radius));
        self.window.paint_quad(quad);
    }

    /// A rounded box with a thin border and a soft shadow: every floating thing.
    pub fn float(&mut self, area: Area, radius: f32, back: Hsla) {
        let shadow = BoxShadow {
            color: gpui::black().opacity(0.28 * self.alpha),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
            inset: false,
        };
        self.window.paint_drop_shadows(area.bounds(), px(radius).into(), &[shadow]);
        self.window.paint_quad(gpui::quad(
            area.bounds(),
            px(radius),
            back.opacity(self.alpha),
            px(1.0),
            self.ink.border.opacity(self.alpha),
            BorderStyle::Solid,
        ));
    }

    pub fn across(&mut self, x: f32, y: f32, width: f32, color: Hsla) {
        self.fill(Area { x, y, w: width, h: 1.0 }, color);
    }

    pub fn down(&mut self, x: f32, y: f32, height: f32, color: Hsla) {
        self.fill(Area { x, y, w: 1.0, h: height }, color);
    }

    /// Paints inside `area` only.
    pub fn clip<R>(&mut self, area: Area, paint: impl FnOnce(&mut Painter<'_>) -> R) -> R {
        let mask = ContentMask { bounds: area.bounds() };
        let (grid, ink, alpha, fonts) = (self.grid, self.ink, self.alpha, self.fonts);
        let cx = &mut *self.cx;
        self.window.with_content_mask(Some(mask), |window| {
            paint(&mut Painter { window, cx, grid, ink, fonts, alpha })
        })
    }

    pub fn shape(
        &mut self,
        text: impl Into<SharedString>,
        runs: &[TextRun],
        size: f32,
        force: Option<f32>,
    ) -> ShapedLine {
        let system = self.window.text_system();
        system.shape_line(text.into(), px(size), runs, force.map(px))
    }

    pub fn show(&mut self, line: &ShapedLine, x: f32, y: f32, height: f32) {
        let origin = point(px(x), px(y));
        // A glyph that cannot be drawn is left out.
        let _ = line.paint(origin, px(height), TextAlign::Left, None, self.window, self.cx);
    }

    fn run(&self, len: usize, font: Font, color: Hsla) -> TextRun {
        TextRun {
            len,
            font,
            color: color.opacity(self.alpha),
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    fn line(&mut self, text: &str, font: &Font, size: f32, color: Hsla) -> ShapedLine {
        // Names and messages may contain control characters.
        let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let run = self.run(text.len(), font.clone(), color);
        self.shape(text, &[run], size, None)
    }

    /// One line centred in the height of `area`; returns its width.
    pub fn write(&mut self, text: &str, font: &Font, color: Hsla, area: Area) -> f32 {
        let size = self.fonts.interface();
        let line = self.line(text, font, size, color);
        self.show(&line, area.x, area.y, area.h);
        f32::from(line.width)
    }

    /// Interface text.
    pub fn ui(&mut self, text: &str, color: Hsla, area: Area) -> f32 {
        let font = self.fonts.ui.clone();
        self.write(text, &font, color, area)
    }

    /// Code, at the size of the editor.
    pub fn code(&mut self, text: &str, color: Hsla, area: Area) -> f32 {
        let (font, size) = (self.fonts.code.clone(), self.fonts.size);
        let line = self.line(text, &font, size, color);
        self.show(&line, area.x, area.y, area.h);
        f32::from(line.width)
    }

    pub fn width(&mut self, text: &str, font: &Font) -> f32 {
        let size = self.fonts.interface();
        f32::from(self.line(text, font, size, gpui::black()).width)
    }

    /// Interface text ending at the right of `area`; returns where it begins.
    pub fn ui_end(&mut self, text: &str, color: Hsla, area: Area) -> f32 {
        let font = self.fonts.ui.clone();
        let x = area.right() - self.width(text, &font);
        self.write(text, &font, color, Area { x, ..area });
        x
    }

    /// An icon of the Nerd Font centred in its room, or nothing without one.
    /// Returns the room taken.
    pub fn icon(&mut self, icon: &str, color: Hsla, area: Area) -> f32 {
        self.icon_sized(icon, color, area, self.fonts.symbol())
    }

    /// The same in a tab or a line of a list.
    pub fn small_icon(&mut self, icon: &str, color: Hsla, area: Area) -> f32 {
        self.icon_sized(icon, color, area, self.fonts.size + 2.0)
    }

    fn icon_sized(&mut self, icon: &str, color: Hsla, area: Area, size: f32) -> f32 {
        let Some(font) = self.fonts.icons.clone() else { return 0.0 };
        let line = self.line(icon, &font, size, color);
        let x = area.x + (size - f32::from(line.width)).max(0.0) / 2.0;
        self.show(&line, x, area.y, area.h);
        size + 5.0
    }

    /// A text field with its caret before the byte `at`.
    pub fn field(&mut self, text: &str, at: Option<usize>, area: Area) {
        let font = self.fonts.ui.clone();
        self.write(text, &font, self.ink.popup_text, area);
        if let Some(at) = at {
            let x = area.x + self.width(&text[..at.min(text.len())], &font);
            let height = self.fonts.size + 4.0;
            let caret = Area { x, y: area.y + (area.h - height) / 2.0, w: 1.5, h: height };
            self.fill(caret, self.ink.accent);
        }
    }
}
