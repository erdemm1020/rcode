//! The colours of a theme, as the window paints them. Themes are the ones of the
//! terminal version: named and indexed colours get fixed values here.
use gpui::{Hsla, Rgba};
use ratatui::style::{Color, Modifier, Style};
use rcode::theme::Theme;

/// What a theme leaves to the terminal.
const TEXT: u32 = 0xd4d7de;
const BACK: u32 = 0x1f2228;
/// The sixteen colours a terminal names.
const ANSI: [u32; 16] = [
    0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf, 0x5c6370,
    0xef7d86, 0xa9d48a, 0xf0cb86, 0x72c0ff, 0xd789ee, 0x67c7d3, 0xffffff,
];

fn hex(value: u32) -> Hsla {
    gpui::rgb(value).into()
}

fn indexed(index: u8) -> u32 {
    match index {
        0..16 => ANSI[usize::from(index)],
        16..232 => {
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * u32::from(v) };
            let n = index - 16;
            level(n / 36) << 16 | level(n / 6 % 6) << 8 | level(n % 6)
        }
        _ => {
            let grey = 8 + 10 * u32::from(index - 232);
            grey << 16 | grey << 8 | grey
        }
    }
}

/// `None` for the terminal's own colour.
pub fn value(color: Color) -> Option<u32> {
    use Color as C;
    let named = |index| Some(ANSI[index]);
    match color {
        C::Reset => None,
        C::Rgb(r, g, b) => Some(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)),
        C::Indexed(index) => Some(indexed(index)),
        C::Black => named(0),
        C::Red => named(1),
        C::Green => named(2),
        C::Yellow => named(3),
        C::Blue => named(4),
        C::Magenta => named(5),
        C::Cyan => named(6),
        C::Gray => named(7),
        C::DarkGray => named(8),
        C::LightRed => named(9),
        C::LightGreen => named(10),
        C::LightYellow => named(11),
        C::LightBlue => named(12),
        C::LightMagenta => named(13),
        C::LightCyan => named(14),
        C::White => named(15),
    }
}

pub fn color(color: Color) -> Option<Hsla> {
    value(color).map(hex)
}

/// `a` moved towards `b` by `amount`, from 0 to 1.
pub fn mix(a: Hsla, b: Hsla, amount: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let part = |x: f32, y: f32| x + (y - x) * amount;
    Rgba { r: part(a.r, b.r), g: part(a.g, b.g), b: part(a.b, b.b), a: part(a.a, b.a) }.into()
}

/// The colours of the text and the background of a style, reversed video and
/// dimming applied, `base` filling what it leaves out.
pub fn pair(style: Style, base: (Hsla, Hsla)) -> (Hsla, Hsla) {
    let mut fg = style.fg.and_then(color).unwrap_or(base.0);
    let mut bg = style.bg.and_then(color).unwrap_or(base.1);
    if style.add_modifier.contains(Modifier::REVERSED) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if style.add_modifier.contains(Modifier::DIM) {
        fg = mix(fg, bg, 0.4);
    }
    (fg, bg)
}

/// The colours of the window, taken once a frame from the theme.
#[derive(Clone, Copy)]
pub struct Ink {
    pub text: Hsla,
    pub back: Hsla,
    pub panel: Hsla,
    pub panel_text: Hsla,
    pub tab_bar: Hsla,
    pub tab_text: Hsla,
    pub status: Hsla,
    pub status_text: Hsla,
    pub popup: Hsla,
    pub popup_text: Hsla,
    pub border: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub hint: Hsla,
    pub strong: Hsla,
    /// The focused row of a list, and the one kept while elsewhere.
    pub chosen: Hsla,
    pub kept: Hsla,
    pub added: Hsla,
    pub modified: Hsla,
    pub deleted: Hsla,
    pub error: Hsla,
    pub warning: Hsla,
}

impl Ink {
    pub fn of(theme: &Theme) -> Self {
        let (text, back) = pair(theme.text, (hex(TEXT), hex(BACK)));
        let base = (text, back);
        let (panel_text, panel) = pair(theme.panel, base);
        let (tab_text, tab_bar) = pair(theme.tab_bar, base);
        let (status_text, status) = pair(theme.status, base);
        let (popup_text, popup) = pair(theme.popup, base);
        let fg = |style: Style, other: Hsla| style.fg.and_then(color).unwrap_or(other);
        // The hints of a theme suit a terminal; small interface text needs more.
        let hint = mix(fg(theme.hint, mix(text, back, 0.55)), text, 0.3);
        let accent = fg(theme.syntax("function"), hex(ANSI[4]));
        let selected = |style: Style, amount: f32| {
            let reversed = style.add_modifier.contains(Modifier::REVERSED);
            match style.bg.and_then(color) {
                Some(bg) if !reversed => bg,
                _ => mix(popup, accent, amount),
            }
        };
        Ink {
            text,
            back,
            panel,
            panel_text,
            tab_bar,
            tab_text,
            status,
            status_text,
            popup,
            popup_text,
            border: mix(popup, text, 0.14),
            line: mix(back, text, 0.09),
            accent,
            hint,
            strong: fg(theme.label, text),
            chosen: selected(theme.panel_focused, 0.35),
            kept: selected(theme.panel_selected, 0.18),
            added: fg(theme.git_added, hex(ANSI[2])),
            modified: fg(theme.git_modified, hex(ANSI[3])),
            deleted: fg(theme.git_deleted, hex(ANSI[1])),
            error: fg(theme.error, hex(ANSI[1])),
            warning: fg(theme.warning, hex(ANSI[3])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_colours_follow_the_terminal_table() {
        assert_eq!(value(Color::Indexed(1)), Some(ANSI[1]));
        assert_eq!(value(Color::Indexed(16)), Some(0x000000));
        assert_eq!(value(Color::Indexed(196)), Some(0xff0000));
        assert_eq!(value(Color::Indexed(232)), Some(0x080808));
        assert_eq!(value(Color::Reset), None);
        assert_eq!(value(Color::Rgb(1, 2, 3)), Some(0x010203));
    }

    #[test]
    fn reversed_video_swaps_the_two_colours() {
        let base = (hex(0x111111), hex(0xeeeeee));
        let style = Style::new().add_modifier(Modifier::REVERSED);
        assert_eq!(pair(style, base), (base.1, base.0));
    }

    #[test]
    fn every_built_in_theme_gives_readable_colours() {
        for (name, _) in rcode::theme::BUILTIN {
            let ink = Ink::of(&Theme::load(name, None).0);
            let far = (ink.text.l - ink.back.l).abs();
            assert!(far > 0.25, "{name}: text too close to the background");
            assert_ne!(ink.chosen, ink.popup, "{name}: the selection shows");
        }
    }
}
