//! The fonts of the window: code, interface and icons.
use crate::paint::Fonts;
use gpui::{FontFallbacks, FontFeatures, Window, WindowTextSystem};

/// Code fonts looked for when none is chosen, the nicest first.
const CODE_FONTS: [&str; 9] = [
    "JetBrains Mono",
    "JetBrainsMono Nerd Font Mono",
    "SF Mono",
    "Menlo",
    "Cascadia Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
];
/// Nerd Fonts asked by name for the icons, the one `--install-font` brings first.
/// Those whose name does not end with "Mono" draw them at their full size.
const NERD_FONTS: [&str; 6] = [
    "JetBrainsMono Nerd Font Propo",
    "Symbols Nerd Font",
    "FiraCode Nerd Font Propo",
    "JetBrainsMono Nerd Font",
    "JetBrainsMono Nerd Font Mono",
    "Symbols Nerd Font Mono",
];
/// Inside code and terminals, an icon must stay in its cell.
const CELL_FONTS: [&str; 3] =
    ["JetBrainsMono Nerd Font Mono", "Symbols Nerd Font Mono", "FiraCode Nerd Font Mono"];
/// Whether the system has a font, without listing them all.
fn installed(system: &WindowTextSystem, family: &str) -> bool {
    let id = system.resolve_font(&gpui::font(family.to_string()));
    system.get_font_for_id(id).is_some_and(|found| found.family == family)
}

/// A Nerd Font for the icons. The usual ones are asked by name: listing every
/// font of the system slows the start down.
fn nerd_font(system: &WindowTextSystem) -> Option<String> {
    if let Some(name) = NERD_FONTS.into_iter().find(|n| installed(system, n)) {
        return Some(name.to_string());
    }
    let names = system.all_font_names();
    let nerd = |name: &&String| name.contains("Nerd Font");
    let mono = names.iter().filter(nerd).find(|n| n.ends_with("Mono"));
    mono.or_else(|| names.iter().find(nerd)).cloned()
}

pub fn load(window: &Window, config: &rcode::config::Gui) -> Fonts {
    let system = window.text_system();
    let wanted = Some(config.font.as_str()).filter(|n| !n.is_empty() && installed(system, n));
    let usual = || CODE_FONTS.into_iter().find(|n| installed(system, n));
    let mut code = gpui::font(wanted.or_else(usual).unwrap_or("Menlo").to_string());
    // Every character keeps its own cell.
    code.features = FontFeatures::disable_ligatures();
    let icons = nerd_font(system);
    let mut ui = gpui::font(".SystemUIFont");
    // Icons written inside a text, as in the status bar.
    let fallback = |name: String| FontFallbacks::from_fonts(vec![name]);
    ui.fallbacks = icons.clone().map(fallback);
    let cell = CELL_FONTS.into_iter().find(|n| installed(system, n)).map(str::to_string);
    code.fallbacks = cell.or_else(|| icons.clone()).map(fallback);
    let icons = icons.map(gpui::font);
    Fonts { code, ui, icons, size: f32::from(config.font_size) }
}
