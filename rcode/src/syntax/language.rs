//! One TOML file per language: built in, adjustable by the user.
use super::Grammar;
use crate::text::Rules;
use serde::Deserialize;
use std::fs;
use std::path::Path;
use toml::{Table, Value};

const BUILTIN: &[(&str, &str)] = &[
    ("rust", include_str!("../../languages/rust.toml")),
    ("c", include_str!("../../languages/c.toml")),
    ("cpp", include_str!("../../languages/cpp.toml")),
    ("javascript", include_str!("../../languages/javascript.toml")),
    ("typescript", include_str!("../../languages/typescript.toml")),
    ("tsx", include_str!("../../languages/tsx.toml")),
    ("python", include_str!("../../languages/python.toml")),
    ("csharp", include_str!("../../languages/csharp.toml")),
    ("markdown", include_str!("../../languages/markdown.toml")),
    ("yaml", include_str!("../../languages/yaml.toml")),
    ("html", include_str!("../../languages/html.toml")),
    ("css", include_str!("../../languages/css.toml")),
    ("xml", include_str!("../../languages/xml.toml")),
];

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Language {
    pub name: String,
    pub grammar: Option<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Whole file names.
    #[serde(default)]
    pub filenames: Vec<String>,
    /// Overrides the editor settings.
    pub tab_width: Option<usize>,
    pub insert_spaces: Option<bool>,
    #[serde(default = "enabled")]
    pub syntax_errors: bool,
    /// Name of the language for its server.
    pub language_id: Option<String>,
    /// Files marking the root folder of a project.
    #[serde(default)]
    pub roots: Vec<String>,
    pub server: Option<Server>,
    /// What starts a comment running to the end of the line.
    pub line_comment: Option<String>,
    /// Characters closed automatically, as pairs such as `"()"`.
    #[serde(default = "pairs")]
    pub pairs: Vec<String>,
    /// A line ending with one of these indents the next.
    #[serde(default = "brackets")]
    pub indent_after: String,
    /// Typing `>` adds the closing tag, and a line ending with a tag indents.
    #[serde(default)]
    pub close_tags: bool,
    /// Colour values are shown in their colour.
    #[serde(default)]
    pub color_preview: bool,
}

/// How to start the language server.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Server {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

impl Language {
    /// Typing habits for files without a language.
    pub fn plain_rules() -> Rules {
        let pairs = pairs();
        let pairs: Vec<&str> = pairs.iter().map(String::as_str).collect();
        Rules::new(&pairs, &brackets(), None)
    }

    pub fn rules(&self) -> Rules {
        let pairs: Vec<&str> = self.pairs.iter().map(String::as_str).collect();
        let mut rules = Rules::new(&pairs, &self.indent_after, self.line_comment.as_deref());
        rules.close_tags = self.close_tags;
        rules.html = self.grammar.as_deref() == Some("html");
        rules
    }
}

fn pairs() -> Vec<String> {
    ["()", "[]", "{}", "\"\""].map(String::from).to_vec()
}

fn brackets() -> String {
    "{([".into()
}

fn enabled() -> bool {
    true
}

pub struct Registry {
    /// Searched in order.
    languages: Vec<Language>,
}

/// Tables are merged key by key; other values are replaced.
fn merge(base: &mut Table, over: Table) {
    for (key, value) in over {
        match (base.get_mut(&key), value) {
            (Some(Value::Table(base)), Value::Table(over)) => merge(base, over),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

fn build(table: Table) -> Result<Language, String> {
    let language: Language = table.try_into().map_err(|e| e.message().to_string())?;
    if let Some(grammar) = language.grammar.as_deref().filter(|g| !Grammar::exists(g)) {
        return Err(format!("grammaire inconnue : {grammar}"));
    }
    if language.tab_width.is_some_and(|w| !(1..=16).contains(&w)) {
        return Err("tab_width doit être entre 1 et 16".into());
    }
    Ok(language)
}

fn table(text: &str) -> Result<Table, String> {
    text.parse().map_err(|e: toml::de::Error| e.message().to_string())
}

impl Registry {
    pub fn builtin() -> Self {
        Self::load(None).0
    }

    /// Built-in languages, adjusted by `<folder>/<name>.toml`. A file with a new
    /// name adds a language. Invalid files are reported and ignored.
    pub fn load(folder: Option<&Path>) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut files: Vec<_> = folder
            .and_then(|f| fs::read_dir(f).ok())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        files.sort();
        let mut added = Vec::new();
        let mut builtin: Vec<(&str, Table, Option<Language>)> = BUILTIN
            .iter()
            .filter_map(|&(stem, text)| {
                let table = table(text).ok()?;
                let language = build(table.clone()).ok();
                Some((stem, table, language))
            })
            .collect();
        for path in files {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let user = fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| table(&t));
            let result = user.and_then(|user| match builtin.iter_mut().find(|b| b.0 == stem) {
                Some((_, base, language)) => {
                    let mut merged = base.clone();
                    merge(&mut merged, user);
                    build(merged).map(|l| *language = Some(l))
                }
                None => build(user).map(|l| added.push(l)),
            });
            if let Err(e) = result {
                // Kept short: the status bar has one line.
                errors.push(format!("languages/{stem}.toml : {e}"));
            }
        }
        // The user's own languages come first, so they can claim any extension.
        let languages = added.into_iter().chain(builtin.into_iter().filter_map(|b| b.2)).collect();
        (Self { languages }, errors)
    }

    pub fn languages(&self) -> &[Language] {
        &self.languages
    }

    pub fn detect(&self, path: &Path) -> Option<&Language> {
        let name = path.file_name()?.to_str()?;
        let extension = path.extension().and_then(|e| e.to_str());
        let named = |l: &&Language| l.filenames.iter().any(|f| f.eq_ignore_ascii_case(name));
        let suffixed = |l: &&Language| {
            extension.is_some_and(|x| l.extensions.iter().any(|e| e.eq_ignore_ascii_case(x)))
        };
        self.languages.iter().find(named).or_else(|| self.languages.iter().find(suffixed))
    }
}
