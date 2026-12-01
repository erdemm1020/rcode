//! Changing one value of a TOML file, leaving comments and layout alone.

/// The byte where a comment starts, outside of strings.
fn comment_start(line: &str) -> Option<usize> {
    let (mut quote, mut escaped) = (None, false);
    for (at, c) in line.char_indices() {
        match quote {
            Some(open) => {
                if c == open && !escaped {
                    quote = None;
                }
                escaped = open == '"' && c == '\\' && !escaped;
            }
            None if c == '#' => return Some(at),
            None if c == '"' || c == '\'' => quote = Some(c),
            None => {}
        }
    }
    None
}

fn header(line: &str) -> Option<&str> {
    let code = &line[..comment_start(line).unwrap_or(line.len())];
    code.trim().strip_prefix('[')?.strip_suffix(']')
}

/// The byte just after `key =` when the line sets `key`.
fn value_start(line: &str, key: &str) -> Option<usize> {
    let trimmed = line.trim_start();
    let rest = [format!("\"{key}\""), format!("'{key}'"), key.to_string()]
        .iter()
        .find_map(|name| trimmed.strip_prefix(name.as_str()))?
        .trim_start()
        .strip_prefix('=')?;
    Some(line.len() - rest.len())
}

/// Sets `key` in `[section]` to the TOML `value`, or removes it with `None`.
pub fn set_value(text: &str, section: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let start = lines.iter().position(|l| header(l) == Some(section));
    if let Some(start) = start {
        let end = lines[start + 1..]
            .iter()
            .position(|l| header(l).is_some())
            .map_or(lines.len(), |n| start + 1 + n);
        let found = (start + 1..end).find_map(|i| Some((i, value_start(&lines[i], key)?)));
        match (found, value) {
            (Some((i, at)), Some(value)) => {
                let line = &lines[i];
                let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
                let body = &line[..line.len() - ending.len()];
                // The comment keeps its distance from the value.
                let tail = match comment_start(&body[at..]) {
                    Some(c) => {
                        let before = &body[at..at + c];
                        let gap = &before[before.trim_end().len()..];
                        format!("{gap}{}", &body[at + c..])
                    }
                    None => String::new(),
                };
                lines[i] = format!("{} {value}{tail}{ending}", &body[..at]);
            }
            (Some((i, _)), None) => {
                lines.remove(i);
            }
            (None, Some(value)) => {
                // After the last line of the section that says something.
                let last = (start..end).rfind(|&i| !lines[i].trim().is_empty()).unwrap_or(start);
                if !lines[last].ends_with('\n') {
                    lines[last].push('\n');
                }
                lines.insert(last + 1, format!("{} = {value}\n", quoted(key)));
            }
            (None, None) => {}
        }
        return lines.concat();
    }
    let Some(value) = value else { return text.to_string() };
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    out + &format!("[{section}]\n{} = {value}\n", quoted(key))
}

/// Keys such as `ctrl+s` need quotes.
fn quoted(key: &str) -> String {
    let bare = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic() || c == '_');
    match bare {
        true => key.to_string(),
        false => format!("\"{}\"", key.replace('\\', "\\\\").replace('"', "\\\"")),
    }
}
