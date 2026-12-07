//! Colour values written in a line of code.
use super::color_names::NAMES;
use std::ops::Range;

#[derive(Debug)]
pub struct ColorHit {
    /// Bytes of the line.
    pub range: Range<usize>,
    pub rgb: (u8, u8, u8),
    /// A name such as `tomato`: only a colour where a value is expected.
    pub named: bool,
}

fn part_of_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, without the `#`.
fn hex(digits: &str) -> Option<(u8, u8, u8)> {
    let value = |from: usize, length: usize| {
        let part = digits.get(from..from + length)?;
        let found = u8::from_str_radix(part, 16).ok()?;
        Some(if length == 1 { found * 17 } else { found })
    };
    let size = match digits.len() {
        3 | 4 => 1,
        6 | 8 => 2,
        _ => return None,
    };
    Some((value(0, size)?, value(size, size)?, value(2 * size, size)?))
}

fn rgb(parts: &[&str]) -> Option<(u8, u8, u8)> {
    let channel = |text: &str| {
        let (number, full) = match text.strip_suffix('%') {
            Some(percent) => (percent, 100.0),
            None => (text, 255.0),
        };
        let number: f64 = number.parse().ok()?;
        Some((number / full * 255.0).round().clamp(0.0, 255.0) as u8)
    };
    Some((channel(parts.first()?)?, channel(parts.get(1)?)?, channel(parts.get(2)?)?))
}

fn hsl(parts: &[&str]) -> Option<(u8, u8, u8)> {
    let hue: f64 = parts.first()?.trim_end_matches("deg").parse().ok()?;
    let percent = |text: &str| {
        let number: f64 = text.strip_suffix('%')?.parse().ok()?;
        Some((number / 100.0).clamp(0.0, 1.0))
    };
    let (saturation, light) = (percent(parts.get(1)?)?, percent(parts.get(2)?)?);
    let reach = saturation * light.min(1.0 - light);
    let channel = |offset: f64| {
        let k = (offset + hue.rem_euclid(360.0) / 30.0) % 12.0;
        let value = light - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (value * 255.0).round() as u8
    };
    Some((channel(0.0), channel(8.0), channel(4.0)))
}

/// A colour function starting at `line`, such as `rgb(0, 0, 0)`: its length and value.
fn function(name: &str, line: &str) -> Option<(usize, (u8, u8, u8))> {
    let inside = line.get(name.len()..)?.strip_prefix('(')?;
    let end = inside.find(')')?;
    let separator = |c: char| c == ',' || c == '/' || c.is_whitespace();
    let parts: Vec<&str> = inside[..end].split(separator).filter(|p| !p.is_empty()).collect();
    let value = match name {
        "rgb" | "rgba" => rgb(&parts),
        "hsl" | "hsla" => hsl(&parts),
        _ => None,
    }?;
    Some((name.len() + end + 2, value))
}

/// The colours written in `line`, from left to right.
pub fn colors(line: &str) -> Vec<ColorHit> {
    let mut found = Vec::new();
    let mut previous = None::<char>;
    let mut skip = 0;
    for (at, c) in line.char_indices() {
        let before = previous.replace(c);
        // `a#b`, `&#38;` and `this.#field` are not colours.
        let glued = before.is_some_and(|p| part_of_word(p) || "#&.".contains(p));
        if at < skip || glued {
            continue;
        }
        let rest = &line[at..];
        let ends = |length: usize| !rest[length..].starts_with(part_of_word);
        let hit = if c == '#' {
            let digits = rest[1..].bytes().take_while(u8::is_ascii_hexdigit).count();
            let value = hex(&rest[1..=digits]).filter(|_| ends(digits + 1));
            value.map(|rgb| (digits + 1, rgb, false))
        } else if c.is_ascii_alphabetic() {
            let length = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            let word = &rest[..length];
            match function(word, rest) {
                Some((length, rgb)) => Some((length, rgb, false)),
                None => {
                    let index = NAMES.binary_search_by_key(&word, |n| n.0).ok();
                    let value = index.filter(|_| ends(length)).map(|i| NAMES[i].1);
                    value.map(|v| (length, ((v >> 16) as u8, (v >> 8) as u8, v as u8), true))
                }
            }
        } else {
            None
        };
        if let Some((length, rgb, named)) = hit {
            found.push(ColorHit { range: at..at + length, rgb, named });
            skip = at + length;
        }
    }
    found
}
