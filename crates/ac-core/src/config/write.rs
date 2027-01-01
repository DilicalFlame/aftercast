//! One value read from or written to `aftercast.toml`, its comments kept.

use super::*;

/// The value at the dotted `key` (e.g. `overlay.brb_screen.pfp_size`) of the config file as it is
/// written, whatever the typed config makes of it. `None` when the file or the key is not there.
pub fn raw_value(path: &Path, key: &str) -> Option<toml::Value> {
    let text = fs::read_to_string(path).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    let mut parts = key.split('.');
    let mut cur = table.get(parts.next()?)?;
    for part in parts {
        cur = cur.as_table()?.get(part)?;
    }
    Some(cur.clone())
}

/// A value written by [`set_value`].
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<String>),
}

/// Sets the dotted `key` (e.g. `stream.chapter_on_brb`) in the config file, or removes it
/// with `None` so the default applies again. Comments and layout of the rest of the file
/// are kept. The result is validated first: an invalid value is refused and nothing is
/// written.
pub fn set_value(path: &Path, key: &str, value: Option<Value>) -> Result<()> {
    set_values(path, [(key, value)])
}

/// [`set_value`] for several keys in one write: all of them are saved, or none.
pub fn set_values<'a>(
    path: &Path,
    values: impl IntoIterator<Item = (&'a str, Option<Value>)>,
) -> Result<()> {
    write_values::<Config>(path, values)
}

/// [`set_values`] for a file that must still read as a `T` afterwards.
pub(super) fn write_values<'a, T: serde::de::DeserializeOwned>(
    path: &Path,
    values: impl IntoIterator<Item = (&'a str, Option<Value>)>,
) -> Result<()> {
    // One writer at a time: the editor saves several settings at once, and each save reads the
    // file, changes it and writes it back, so two at the same moment would lose one.
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _writing = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(Error::io(path)(e)),
    };
    let refuse = |message: String| {
        Error::Toml(crate::error::TomlError {
            path: path.to_path_buf(),
            line: 1,
            col: 1,
            message,
        })
    };
    // A file that does not parse is reported with its line and column, and left alone.
    parse_toml::<toml::Table>(path, &text)?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| refuse(e.to_string()))?;
    // In a file of only comments they are the document's trailing text; keep them on top.
    let only_comments = doc.as_table().is_empty();
    let mut first_table = None;
    for (key, value) in values {
        set_in(&mut doc, key, value).map_err(refuse)?;
        first_table = first_table.or_else(|| key.split_once('.').map(|(t, _)| t.to_owned()));
    }
    if only_comments
        && let Some(first) = first_table
        && let Some(t) = doc.get_mut(&first).and_then(toml_edit::Item::as_table_mut)
    {
        let head = doc_trailing(&text);
        t.decor_mut().set_prefix(head);
        doc.set_trailing("");
    }
    let new = doc.to_string();
    parse_toml::<T>(path, &new)?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, &new).map_err(Error::io(&tmp))?;
    fs::rename(&tmp, path).map_err(Error::io(path))
}

/// Sets or removes one dotted key in the document.
pub(super) fn set_in(
    doc: &mut toml_edit::DocumentMut,
    key: &str,
    value: Option<Value>,
) -> std::result::Result<(), String> {
    let parts: Vec<&str> = key.split('.').collect();
    let (name, tables) = parts.split_last().expect("split yields one part");
    // A table may be written inline: `links = { text = "..." }`.
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for part in tables {
        if !table.contains_key(part) {
            let mut new = toml_edit::Table::new();
            new.set_implicit(false);
            table.insert(part, toml_edit::Item::Table(new));
        }
        table = table
            .get_mut(part)
            .and_then(toml_edit::Item::as_table_like_mut)
            .ok_or_else(|| format!("{key}: {part} is not a table"))?;
    }
    match value {
        None => {
            table.remove(name);
        }
        Some(value) => {
            let value = match value {
                Value::Bool(b) => toml_edit::value(b),
                Value::Int(i) => toml_edit::value(i),
                Value::Float(f) => toml_edit::value(f),
                Value::Text(t) => toml_edit::value(t),
                Value::List(l) => toml_edit::value(l.into_iter().collect::<toml_edit::Array>()),
            };
            // Keep a trailing comment on the line, in the same column, if the key had one.
            let old = table.get(name).and_then(toml_edit::Item::as_value).cloned();
            table.insert(name, value);
            if let (Some(old), Some(v)) = (
                old,
                table.get_mut(name).and_then(toml_edit::Item::as_value_mut),
            ) {
                let width = |v: &toml_edit::Value| {
                    let mut v = v.clone();
                    v.decor_mut().clear();
                    v.to_string().chars().count()
                };
                let (was, now) = (width(&old), width(v));
                let mut decor = old.decor().clone();
                let suffix = decor.suffix().and_then(|s| s.as_str()).map(str::to_owned);
                if let Some(suffix) = suffix {
                    let comment = suffix.trim_start_matches(' ');
                    let spaces = suffix.len() - comment.len();
                    if comment.starts_with('#') && spaces > 1 {
                        let keep = (spaces + was).saturating_sub(now).max(1);
                        decor.set_suffix(format!("{}{comment}", " ".repeat(keep)));
                    }
                }
                *v.decor_mut() = decor;
            }
        }
    }
    Ok(())
}

/// The text of a file that holds no keys or tables (comments and blank lines), ending in a
/// newline.
pub(super) fn doc_trailing(text: &str) -> String {
    let mut head = text.trim_end().to_owned();
    if !head.is_empty() {
        head.push('\n');
    }
    head
}
