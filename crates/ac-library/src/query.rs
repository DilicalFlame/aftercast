//! What a search box understands: plain words plus `series:`, `kind:`, `since:` and
//! `until:` filters, dates, and fuzzy matching of names.

use chrono::{Duration, NaiveDate};

/// Everything that can be found, by `kind:`.
pub const KINDS: [&str; 10] = [
    "spoken", "chat", "question", "typed", "shell", "screen", "commit", "chapter", "note", "quest",
];

/// The kind a user's word means (`say`, `keys`, `ocr`...), if any.
pub fn kind_name(word: &str) -> Option<&'static str> {
    let w = word.trim().to_lowercase();
    Some(match w.as_str() {
        "spoken" | "say" | "said" | "speech" | "voice" | "transcript" => "spoken",
        "chat" | "message" | "messages" => "chat",
        "question" | "questions" | "q" => "question",
        "typed" | "keys" | "key" | "keyboard" | "typing" => "typed",
        "shell" | "cmd" | "command" | "commands" | "terminal" => "shell",
        "screen" | "ocr" | "code" | "text" => "screen",
        "commit" | "commits" | "git" => "commit",
        "chapter" | "chapters" | "checkpoint" => "chapter",
        "note" | "notes" => "note",
        "quest" | "quests" => "quest",
        _ => return None,
    })
}

/// A parsed search line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    /// What is left after the filters: the words to look for.
    pub text: String,
    pub series: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub kinds: Vec<&'static str>,
    /// Filters that were not understood (`kind:foo`), to tell the user.
    pub problems: Vec<String>,
}

/// Splits `series:rdd kind:chat,typed since:2w borrow checker` into filters and words.
pub fn parse(input: &str) -> Query {
    let mut q = Query::default();
    let mut words = Vec::new();
    for tok in input.split_whitespace() {
        match tok.split_once(':') {
            Some(("series", v)) if !v.is_empty() => q.series = Some(v.to_owned()),
            Some(("since", v)) if !v.is_empty() => q.since = Some(v.to_owned()),
            Some(("until", v)) if !v.is_empty() => q.until = Some(v.to_owned()),
            Some(("kind" | "in", v)) if !v.is_empty() => {
                for k in v.split(',') {
                    match kind_name(k) {
                        Some(k) if !q.kinds.contains(&k) => q.kinds.push(k),
                        Some(_) => {}
                        None => q.problems.push(format!("unknown kind {k:?}")),
                    }
                }
            }
            _ => words.push(tok),
        }
    }
    q.text = words.join(" ");
    q
}

/// `2026-11-20`, `today`, `yesterday`, `7d`, `2w` or `1m` (30 days), as a date.
pub fn parse_when(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let t = text.trim().to_lowercase();
    match t.as_str() {
        "today" => return Some(today),
        "yesterday" => return today.pred_opt(),
        _ => {}
    }
    if let Ok(d) = NaiveDate::parse_from_str(&t, "%Y-%m-%d") {
        return Some(d);
    }
    let n: i64 = t.get(..t.len().checked_sub(1)?)?.parse().ok()?;
    match t.chars().last()? {
        'd' => Some(today - Duration::days(n)),
        'w' => Some(today - Duration::weeks(n)),
        'm' => Some(today - Duration::days(30 * n)),
        _ => None,
    }
}

/// How well `query` matches `hay`, or none. Every word must match: as a part of the text
/// (best) or as letters in order (`rstprs` finds "rust parser").
pub fn fuzzy(query: &str, hay: &str) -> Option<i32> {
    let hay = hay.to_lowercase();
    let mut score = 0;
    for word in query.to_lowercase().split_whitespace() {
        if let Some(at) = hay.find(word) {
            let starts_word = at == 0 || !hay[..at].ends_with(|c: char| c.is_alphanumeric());
            score += 100 + if starts_word { 20 } else { 0 };
            continue;
        }
        let mut letters = hay.chars().enumerate();
        let mut last = None;
        let mut gaps = 0;
        for c in word.chars() {
            let (i, _) = letters.find(|(_, h)| *h == c)?;
            if let Some(l) = last {
                gaps += i - l - 1;
            }
            last = Some(i);
        }
        score += 50 - gaps.min(40) as i32;
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_dates_and_fuzzy() {
        let q = parse("series:rdd kind:chat,say,nope since:2w borrow checker until:today");
        assert_eq!(q.text, "borrow checker");
        assert_eq!(q.series.as_deref(), Some("rdd"));
        assert_eq!(q.kinds, ["chat", "spoken"]);
        assert_eq!(q.since.as_deref(), Some("2w"));
        assert_eq!(q.problems.len(), 1);
        assert_eq!(parse("http://x.com a:b").text, "http://x.com a:b");

        let today = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
        let d = |s| parse_when(s, today).map(|d| d.to_string());
        assert_eq!(d("7d").as_deref(), Some("2026-11-17"));
        assert_eq!(d("yesterday").as_deref(), Some("2026-11-23"));
        assert_eq!(d("2026-01-02").as_deref(), Some("2026-01-02"));
        assert_eq!(d("soon"), None);
        assert!(fuzzy("rstprs", "writing a rust parser").is_some());
        assert!(fuzzy("python", "writing a rust parser").is_none());
        assert!(fuzzy("parser", "parser").unwrap() > fuzzy("prsr", "parser").unwrap());
    }
}
