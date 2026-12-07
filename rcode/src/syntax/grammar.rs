//! The grammars built into the editor and their highlighting rules.
use tree_sitter::{Language, Query};
use tree_sitter_javascript as js;
use tree_sitter_typescript as ts;

pub struct Grammar {
    pub(super) language: Language,
    pub(super) query: Query,
    /// Markdown parses the text inside its blocks with a second grammar.
    pub(super) inline: Option<(Language, Query)>,
    /// Code of other languages held by this one: the scripts and styles of a page.
    pub(super) injected: Vec<Injection>,
}

pub(super) struct Injection {
    /// Finds the nodes holding the other language, in a tree of this one.
    pub find: Query,
    pub language: Language,
    pub query: Query,
}

type Source = (Language, Vec<&'static str>);

/// Selectors, values and units told apart.
const CSS: &str = r#"
(class_selector (class_name) @type)
(id_selector (id_name) @constructor)
(plain_value) @constant
(attribute_selector (plain_value) @string)
(unit) @number
((property_name) @variable (#match? @variable "^--"))
((plain_value) @variable (#match? @variable "^--"))
"#;

/// The quotes of a value in its colour, as in other editors.
const XML: &str = r#"
(AttValue ["\"" "'"] @string)
"#;

/// Elements of a page, and the language of what they hold.
const PAGE: [(&str, &str); 2] = [("script_element", "javascript"), ("style_element", "css")];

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
        "html" => (tree_sitter_html::LANGUAGE.into(), vec![tree_sitter_html::HIGHLIGHTS_QUERY]),
        "css" => (tree_sitter_css::LANGUAGE.into(), vec![tree_sitter_css::HIGHLIGHTS_QUERY, CSS]),
        "xml" => {
            (tree_sitter_xml::LANGUAGE_XML.into(), vec![tree_sitter_xml::XML_HIGHLIGHT_QUERY, XML])
        }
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
        let held: &[(&str, &str)] = if name == "html" { &PAGE } else { &[] };
        let injected = held
            .iter()
            .map(|(element, other)| {
                let find = compile(&language, &format!("({element} (raw_text) @code)"))?;
                let (language, rules) =
                    source(other).ok_or_else(|| format!("grammaire inconnue : {other}"))?;
                let query = compile(&language, &rules.join("\n"))?;
                Ok(Injection { find, language, query })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self { language, query, inline, injected })
    }

    /// Name of a colour class returned by `paint`, such as `"keyword"`.
    pub fn capture_name(&self, id: u16) -> &str {
        let mut id = usize::from(id);
        for query in self.queries() {
            let names = query.capture_names();
            match names.get(id) {
                Some(name) => return name,
                None => id -= names.len(),
            }
        }
        ""
    }

    /// In the order their capture numbers follow each other.
    fn queries(&self) -> impl Iterator<Item = &Query> {
        let inline = self.inline.iter().map(|i| &i.1);
        [&self.query].into_iter().chain(inline).chain(self.injected.iter().map(|i| &i.query))
    }

    /// The number of the first capture of an injected language.
    pub(super) fn offset_of(&self, injection: usize) -> u16 {
        let before = self.queries().count() - self.injected.len() + injection;
        self.queries().take(before).map(|q| q.capture_names().len() as u16).sum()
    }
}
