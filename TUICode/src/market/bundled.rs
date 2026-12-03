//! The themes shipped inside the program. `tests/market.rs` checks the list
//! against `market/index.toml`.
macro_rules! bundled {
    ($($name:literal,)*) => {
        pub(super) const THEMES: &[(&str, &str)] =
            &[$(($name, include_str!(concat!("../../market/", $name, ".toml"))),)*];
    };
}

bundled! {
    "dracula",
    "nord",
    "gruvbox-dark",
    "solarized-dark",
    "monokai",
    "tokyo-night",
    "tokyo-night-storm",
    "catppuccin-mocha",
    "catppuccin-macchiato",
    "catppuccin-frappe",
    "rose-pine",
    "rose-pine-moon",
    "kanagawa-wave",
    "kanagawa-dragon",
    "everforest-dark",
    "ayu-dark",
    "ayu-mirage",
    "github-dark",
    "night-owl",
    "palenight",
    "horizon",
    "synthwave-84",
    "iceberg",
    "gruvbox-light",
    "solarized-light",
    "catppuccin-latte",
    "rose-pine-dawn",
    "ayu-light",
    "github-light",
    "everforest-light",
    "tokyo-night-day",
    "kanagawa-lotus",
}
