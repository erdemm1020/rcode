//! The commands offered by the palette and their loose search.
use crate::action::Action;

/// `(label, action name)`
const COMMANDS: &[(&str, &str)] = &[
    ("Fichier : enregistrer", "save"),
    ("Fichier : enregistrer sous", "save_as"),
    ("Fichier : tout enregistrer", "save_all"),
    ("Fichier : ouvrir un fichier ou un dossier", "open"),
    ("Fichier : nouveau document sans nom", "new"),
    ("Fichier : créer un fichier", "new_file"),
    ("Fichier : créer un dossier", "new_folder"),
    ("Fichier : renommer", "rename"),
    ("Fichier : supprimer", "delete_entry"),
    ("Onglet : fermer", "close"),
    ("Onglet : suivant", "next_file"),
    ("Onglet : précédent", "prev_file"),
    ("Écran : diviser à droite", "split_right"),
    ("Écran : diviser en bas", "split_down"),
    ("Écran : panneau suivant", "next_pane"),
    ("Écran : panneau précédent", "prev_pane"),
    ("Écran : fermer le panneau", "close_pane"),
    ("Onglet : déplacer à gauche", "move_tab_left"),
    ("Onglet : déplacer à droite", "move_tab_right"),
    ("Onglet : garder ouvert", "keep_tab"),
    ("Onglet : fermer les autres", "close_others"),
    ("Fichier : copier le chemin", "copy_path"),
    ("Fichier : copier le chemin relatif", "copy_relative_path"),
    ("Explorateur : montrer le fichier actif", "reveal_in_explorer"),
    ("Menu contextuel", "context_menu"),
    ("Écran : élargir", "wider"),
    ("Écran : rétrécir", "narrower"),
    ("Écran : agrandir en hauteur", "taller"),
    ("Écran : réduire en hauteur", "shorter"),
    ("Explorateur : afficher ou masquer", "toggle_explorer"),
    ("Explorateur : donner ou rendre le focus", "focus_explorer"),
    ("Explorateur : actualiser", "refresh"),
    ("Explorateur : fichiers cachés", "toggle_hidden"),
    ("Édition : annuler", "undo"),
    ("Édition : rétablir", "redo"),
    ("Édition : copier", "copy"),
    ("Édition : couper", "cut"),
    ("Édition : coller", "paste"),
    ("Édition : tout sélectionner", "select_all"),
    ("Édition : indenter", "indent"),
    ("Édition : désindenter", "outdent"),
    ("Recherche : ouvrir un fichier du projet", "find_file"),
    ("Recherche : dans le projet", "search_project"),
    ("Projet : chercher et remplacer", "replace_project"),
    ("Recherche : chercher", "find"),
    ("Recherche : remplacer", "replace"),
    ("Recherche : occurrence suivante", "find_next"),
    ("Recherche : occurrence précédente", "find_prev"),
    ("Code : compléter", "complete"),
    ("Code : aller à la définition", "goto_definition"),
    ("Code : trouver les références", "find_references"),
    ("Code : renommer le symbole", "rename_symbol"),
    ("Code : revenir en arrière", "go_back"),
    ("Code : diagnostic suivant", "next_diagnostic"),
    ("Code : diagnostic précédent", "prev_diagnostic"),
    ("Code : liste des diagnostics", "diagnostics"),
    ("LSP : redémarrer les serveurs", "restart_servers"),
    ("Terminal : afficher ou masquer", "toggle_terminal"),
    ("Terminal : nouveau", "new_terminal"),
    ("Terminal : fermer", "close_terminal"),
    ("Terminal : suivant", "next_terminal"),
    ("Terminal : précédent", "prev_terminal"),
    ("IA : suggérer maintenant", "suggest"),
    ("IA : accepter la suggestion", "accept_suggestion"),
    ("Claude Code : ouvrir à droite", "claude_code"),
    ("Claude Code : envoyer la sélection", "send_to_claude"),
    ("Affichage : retour à la ligne", "toggle_wrap"),
    ("Git : indexer et commiter", "git_panel"),
    ("Git : diff du fichier", "git_diff"),
    ("Git : diff du projet", "git_diff_project"),
    ("Git : changement suivant", "next_change"),
    ("Git : changement précédent", "prev_change"),
    ("Réglages : ouvrir la fenêtre", "settings"),
    ("Thèmes : ouvrir le marché", "theme_market"),
    ("Informations sur le symbole", "show_info"),
    ("Formater le document", "format_document"),
    ("Correction rapide", "quick_fix"),
    ("Réglages : ouvrir le fichier de configuration", "open_config"),
    ("Réglages : basculer le mode Vim", "toggle_vim"),
    ("Application : quitter", "quit"),
];

pub const COMMAND_COUNT: usize = COMMANDS.len();

pub struct Command {
    pub label: &'static str,
    /// The action's name in the configuration.
    pub name: &'static str,
    pub action: Action,
}

pub fn commands() -> Vec<Command> {
    COMMANDS
        .iter()
        .filter_map(|&(label, name)| {
            Some(Command { label, name, action: Action::from_name(name)? })
        })
        .collect()
}

/// Lowercase without French accents.
pub(crate) fn fold(text: &str) -> Vec<char> {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Higher is better: whole substrings first, then letters in order.
pub(crate) fn score(query: &[char], label: &[char]) -> Option<i64> {
    if query.is_empty() {
        return Some(0);
    }
    if let Some(at) = label.windows(query.len()).position(|w| w == query) {
        return Some(100_000 - (at * 100 + label.len()) as i64);
    }
    let (mut total, mut next, mut previous) = (0, 0, None);
    for &wanted in query.iter().filter(|c| !c.is_whitespace()) {
        let at = next + label[next..].iter().position(|&c| c == wanted)?;
        let word_start = at == 0 || !label[at - 1].is_alphanumeric();
        total += i64::from(word_start) * 10 + i64::from(previous == at.checked_sub(1)) * 5;
        total -= (at - next) as i64;
        (previous, next) = (Some(at), at + 1);
    }
    Some(total)
}

/// Indices of the matching labels, best first.
pub fn rank<'a>(query: &str, labels: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let query = fold(query);
    let mut found: Vec<(i64, usize)> = labels
        .enumerate()
        .filter_map(|(i, label)| Some((score(&query, &fold(label))?, i)))
        .collect();
    found.sort_by_key(|&(score, i)| (-score, i));
    found.into_iter().map(|(_, i)| i).collect()
}

/// Indices into `commands()`, best match first.
pub fn filter(query: &str) -> Vec<usize> {
    rank(query, COMMANDS.iter().map(|c| c.0))
}
