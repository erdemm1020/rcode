//! The grammars built into the editor and their highlighting rules.
use tree_sitter::{Language, Query};
use tree_sitter_javascript as js;
use tree_sitter_typescript as ts;

pub struct Grammar {
    pub(super) language: Language,
    pub(super) query: Query,
    /// Markdown parses the text inside its blocks with a second grammar.
    pub(super) inline: Option<(Language, Query)>,
}

type Source = (Language, Vec<&'static str>);

/// Rules listed later take precedence.
fn source(name: &str) -> Option<Source> {
    Some(match name {
        "rust" => (tree_sitter_rust::LANGUAGE.into(), vec![tree_sitter_rust::HIGHLIGHTS_QUERY]),
        "c" => (tree_sitter_c::LANGUAGE.into(), vec![tree_sitter_c::HIGHLIGHT_QUERY]),
        "cpp" => (
            tree_sitter_cpp::LANGUAGE.into(),
            vec![tree_sitter_c::HIGHLIGHT_QUERY, tree_sitter_cpp::HIGHLIGHT_QUERY],
        ),
        "javascript" => (js::LANGUAGE.into(), vec![js::HIGHLIGHT_QUERY, js::JSX_HIGHLIGHT_QUERY]),
        "typescript" => {
            (ts::LANGUAGE_TYPESCRIPT.into(), vec![js::HIGHLIGHT_QUERY, ts::HIGHLIGHTS_QUERY])
        }
        "tsx" => (
            ts::LANGUAGE_TSX.into(),
            vec![js::HIGHLIGHT_QUERY, js::JSX_HIGHLIGHT_QUERY, ts::HIGHLIGHTS_QUERY],
        ),
        "python" => {
            (tree_sitter_python::LANGUAGE.into(), vec![tree_sitter_python::HIGHLIGHTS_QUERY])
        }
        "csharp" => {
            (tree_sitter_c_sharp::LANGUAGE.into(), vec![tree_sitter_c_sharp::HIGHLIGHTS_QUERY])
        }
        "markdown" => {
            (tree_sitter_md::LANGUAGE.into(), vec![tree_sitter_md::HIGHLIGHT_QUERY_BLOCK])
        }
        "yaml" => (tree_sitter_yaml::LANGUAGE.into(), vec![tree_sitter_yaml::HIGHLIGHTS_QUERY]),
        _ => return None,
    })
}

/// The parser of a built-in grammar, without its colouring rules.
pub fn tree_sitter_language(name: &str) -> Option<Language> {
    source(name).map(|s| s.0)
}

impl Grammar {
    pub fn exists(name: &str) -> bool {
        source(name).is_some()
    }

    /// Compiles the rules, which can take tens of milliseconds.
    pub fn load(name: &str) -> Result<Self, String> {
        let (language, rules) =
            source(name).ok_or_else(|| format!("grammaire inconnue : {name}"))?;
        let compile = |language: &Language, rules: &str| {
            Query::new(language, rules).map_err(|e| format!("règles de {name} : {e}"))
        };
        let query = compile(&language, &rules.join("\n"))?;
        let inline = match name {
            "markdown" => {
                let language: Language = tree_sitter_md::INLINE_LANGUAGE.into();
                let query = compile(&language, tree_sitter_md::HIGHLIGHT_QUERY_INLINE)?;
                Some((language, query))
            }
            _ => None,
        };
        Ok(Self { language, query, inline })
    }

    /// Name of a colour class returned by `paint`, such as `"keyword"`.
    pub fn capture_name(&self, id: u16) -> &str {
        let id = usize::from(id);
        let block = self.query.capture_names();
        let inline = || self.inline.as_ref()?.1.capture_names().get(id - block.len()).copied();
        block.get(id).copied().or_else(inline).unwrap_or("")
    }
}
