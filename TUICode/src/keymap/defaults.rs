//! The bindings built into the editor.

pub(super) const EDITOR: &[(&str, &str)] = &[
    ("ctrl+s", "save"),
    ("alt+s", "save_as"),
    ("ctrl+shift+s", "save_as"),
    ("ctrl+o", "open"),
    ("ctrl+n", "new"),
    ("ctrl+w", "close"),
    ("ctrl+q", "quit"),
    ("ctrl+pagedown", "next_file"),
    ("f6", "next_file"),
    ("ctrl+pageup", "prev_file"),
    ("shift+f6", "prev_file"),
    ("ctrl+z", "undo"),
    ("ctrl+y", "redo"),
    ("ctrl+shift+z", "redo"),
    ("ctrl+c", "copy"),
    ("ctrl+x", "cut"),
    ("ctrl+v", "paste"),
    ("ctrl+a", "select_all"),
    ("ctrl+f", "find"),
    ("ctrl+r", "replace"),
    ("ctrl+h", "replace"),
    ("f3", "find_next"),
    ("shift+f3", "find_prev"),
    ("enter", "newline"),
    ("shift+enter", "newline"),
    ("backspace", "backspace"),
    ("shift+backspace", "backspace"),
    ("delete", "delete"),
    ("ctrl+backspace", "delete_word_left"),
    ("alt+backspace", "delete_word_left"),
    ("ctrl+delete", "delete_word_right"),
    ("alt+delete", "delete_word_right"),
    ("tab", "indent"),
    ("shift+tab", "outdent"),
    ("esc", "cancel"),
    ("f1", "palette"),
    ("ctrl+g", "git_diff"),
    ("alt+down", "next_change"),
    ("alt+up", "prev_change"),
    ("ctrl+p", "find_file"),
    ("ctrl+k", "search_project"),
    ("ctrl+shift+f", "search_project"),
    ("ctrl+shift+p", "palette"),
    ("ctrl+b", "toggle_explorer"),
    ("ctrl+e", "focus_explorer"),
    ("ctrl+\\", "split_right"),
    // What older terminals send for Ctrl+\ and Ctrl+].
    ("ctrl+4", "split_right"),
    ("ctrl+]", "split_down"),
    ("ctrl+5", "split_down"),
    // Brackets and backslash need several modifiers on some layouts (AZERTY).
    ("f7", "split_right"),
    ("f8", "split_down"),
    ("f4", "next_pane"),
    ("shift+f4", "prev_pane"),
    ("f5", "refresh"),
    ("ctrl+j", "toggle_terminal"),
    ("f10", "toggle_terminal"),
    ("shift+f10", "context_menu"),
    ("ctrl+,", "settings"),
    ("shift+f1", "settings"),
    ("ctrl+alt+right", "wider"),
    ("ctrl+alt+left", "narrower"),
    ("ctrl+alt+up", "taller"),
    ("ctrl+alt+down", "shorter"),
    ("ctrl+space", "complete"),
    ("f12", "goto_definition"),
    ("shift+f12", "find_references"),
    ("f2", "rename_symbol"),
    ("ctrl+t", "go_back"),
    ("f9", "next_diagnostic"),
    ("shift+f9", "prev_diagnostic"),
    // Option+arrows in macOS Terminal.
    ("alt+b", "move_word_left"),
    ("alt+f", "move_word_right"),
];

/// Cursor keys; each is also bound with Shift to the `select_` variant.
pub(super) const MOTIONS: &[(&str, &str)] = &[
    ("left", "left"),
    ("right", "right"),
    ("up", "up"),
    ("down", "down"),
    ("ctrl+left", "word_left"),
    ("alt+left", "word_left"),
    ("ctrl+right", "word_right"),
    ("alt+right", "word_right"),
    ("home", "home"),
    ("end", "end"),
    ("pageup", "page_up"),
    ("pagedown", "page_down"),
    ("ctrl+home", "doc_start"),
    ("ctrl+end", "doc_end"),
];

pub(super) const PROMPT: &[(&str, &str)] = &[
    ("enter", "confirm"),
    ("shift+enter", "find_prev"),
    ("down", "find_next"),
    ("up", "find_prev"),
    ("tab", "next_field"),
    ("shift+tab", "next_field"),
    ("ctrl+a", "replace_all"),
    ("alt+enter", "replace_all"),
    ("ctrl+t", "toggle_case"),
    ("alt+c", "toggle_case"),
];

pub(super) const EXPLORER: &[(&str, &str)] = &[
    ("enter", "confirm"),
    ("a", "new_file"),
    ("f", "new_folder"),
    ("r", "rename"),
    ("f2", "rename"),
    ("d", "delete_entry"),
    ("delete", "delete_entry"),
    (".", "toggle_hidden"),
];

pub(super) const LIST: &[(&str, &str)] =
    &[("enter", "confirm"), ("ctrl+t", "toggle_case"), ("alt+c", "toggle_case")];

pub(super) const TERMINAL: &[(&str, &str)] = &[
    ("ctrl+j", "toggle_terminal"),
    ("f10", "toggle_terminal"),
    ("f4", "focus_editor"),
    ("f1", "palette"),
    ("ctrl+pagedown", "next_terminal"),
    ("ctrl+pageup", "prev_terminal"),
    ("shift+pageup", "terminal_page_up"),
    ("shift+pagedown", "terminal_page_down"),
    ("ctrl+shift+c", "copy"),
    ("ctrl+shift+v", "paste"),
    ("ctrl+alt+up", "taller"),
    ("ctrl+alt+down", "shorter"),
];

pub(super) const VIM: &[(&str, &str)] = &[("ctrl+o", "go_back")];
/// Ctrl keys the Vim engine takes from the editor.
pub(super) const VIM_CTRL: &str = "rdufbwc[";
/// Letters added to the explorer with Vim controls.
pub(super) const VIM_EXPLORER: &[(&str, &str)] =
    &[("j", "move_down"), ("k", "move_up"), ("h", "move_left"), ("l", "move_right")];

pub(super) const COMPLETION: &[(&str, &str)] = &[("enter", "confirm"), ("tab", "confirm")];
