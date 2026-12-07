//! Pictures: decoded and prepared for the terminal off the main thread.
mod worker;

pub use ratatui_image::picker::Picker;
pub use worker::{Reply, Request, Worker};

use image::{DynamicImage, ImageReader};
use ratatui_image::picker::ProtocolType;
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use std::path::Path;
use std::time::Duration;

const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];
/// Larger pictures are reduced once decoded: no terminal shows more.
const MAX_SIDE: u32 = 4096;
/// How long the terminal may take to say what it can draw.
const ANSWER: Duration = Duration::from_millis(500);

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(e)))
}

pub struct Decoded {
    /// Size in the file.
    pub width: u32,
    pub height: u32,
    pub pixels: DynamicImage,
}

/// Reads a picture; of an animation, the first frame.
pub fn decode(path: &Path) -> Result<Decoded, String> {
    let unreadable = |e: &dyn std::fmt::Display| format!("Image illisible : {e}");
    let reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|e| unreadable(&e))?;
    // The decoder refuses pictures needing absurd amounts of memory.
    let mut pixels = reader.decode().map_err(|e| unreadable(&e))?;
    let (width, height) = (pixels.width(), pixels.height());
    if width.max(height) > MAX_SIDE {
        pixels = pixels.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    Ok(Decoded { width, height, pixels })
}

/// Asks the terminal what it can draw, unless the setting decides. Must not run
/// while something else reads the terminal.
pub fn detect(setting: &str) -> Picker {
    let forced = match setting {
        "halfblocks" => return Picker::halfblocks(),
        "kitty" => Some(ProtocolType::Kitty),
        "iterm2" => Some(ProtocolType::Iterm2),
        "sixel" => Some(ProtocolType::Sixel),
        _ => None,
    };
    let options = QueryStdioOptions { timeout: ANSWER, ..QueryStdioOptions::default() };
    // The size of a character is needed even for a forced protocol.
    let mut picker =
        Picker::from_query_stdio_with_options(options).unwrap_or_else(|_| Picker::halfblocks());
    if let Some(protocol) = forced {
        picker.set_protocol_type(protocol);
    }
    picker
}

/// True when pictures are drawn as pixels, over the characters.
pub fn draws_pixels(picker: &Picker) -> bool {
    picker.protocol_type() != ProtocolType::Halfblocks
}
