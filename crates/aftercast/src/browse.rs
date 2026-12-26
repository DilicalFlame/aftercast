//! The library behind one prompt (`aftercast browse`): what a prompt line means, the rows it
//! lists, and what whoever draws them asks for (a [`Backend`]). `ac-tui` draws it.

// ---------------------------------------------------------------------------------------
// What the caller provides

/// One hit inside a session: what was said, typed, chatted...
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// `spoken`, `chat`, `shell`...
    pub kind: String,
    pub session: String,
    /// Where in the recording (`0:12:30`).
    pub when: String,
    pub who: String,
    pub text: String,
    /// `words`, `meaning`, `words+meaning`, or empty.
    pub how: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionRow {
    pub name: String,
    pub date: String,
    pub series: String,
    pub status: String,
    pub length: String,
    /// How far the after-stream steps got: `post clips render`.
    pub steps: String,
    pub title: String,
    pub rehearse: bool,
    /// The session folder.
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeriesRow {
    pub slug: String,
    pub name: String,
    pub episodes: usize,
    pub length: String,
    pub next: u32,
    pub current: bool,
}

/// Something that changes things; the backend does it after the user confirmed.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    DeleteSession(String),
    UseSeries(String),
    NewSeries(String),
    PruneSeries { slug: String, drop: bool },
}

/// What choosing an action does.
#[derive(Debug, Clone, PartialEq)]
pub enum Run {
    /// Read a page of the item it is for in the pager (`description`, `transcript`,
    /// `digest`, or `hit`).
    Page(String),
    /// Do it now.
    Do(Action),
    /// Show what it does and ask first.
    Ask(Action),
    /// Run `aftercast <args>` in the terminal.
    External(Vec<String>),
    /// Open a folder.
    Folder(String),
    /// Ask for a name, then make a series.
    NewSeries,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommandRow {
    pub title: String,
    pub detail: String,
    pub run: Run,
}

/// A row of a list.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Hit(Row),
    Session(SessionRow),
    Series(SeriesRow),
    Command(CommandRow),
    /// A line of the menu shown while the prompt is empty (never from a backend).
    Menu(MenuRow),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuRow {
    /// What it puts in the prompt.
    pub insert: String,
    pub scope: Scope,
}

/// Which list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Everything,
    Sessions,
    Series,
    Actions,
}

impl Scope {
    pub const ALL: [Scope; 4] = [
        Scope::Everything,
        Scope::Sessions,
        Scope::Series,
        Scope::Actions,
    ];

    pub fn sigil(self) -> &'static str {
        match self {
            Self::Everything => "",
            Self::Sessions => "@",
            Self::Series => "#",
            Self::Actions => ">",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Everything => "everything",
            Self::Sessions => "sessions",
            Self::Series => "series",
            Self::Actions => "actions",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Everything => "session names, and every word said, chatted, typed or shown",
            Self::Sessions => "the sessions, newest first, with their status and steps",
            Self::Series => "the series, and which one the next stream goes to",
            Self::Actions => "what can be done with the selected item (read, post, delete...)",
        }
    }
}

/// What the prompt says, parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub scope: Scope,
    pub text: String,
    pub filters: Vec<(String, String)>,
}

impl Query {
    /// The query a prompt line means.
    pub fn parse(input: &str) -> Self {
        parse(input)
    }

    pub fn filter(&self, key: &str) -> Option<&str> {
        self.filters
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// A completion offered by the backend (series names, sessions...).
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub value: String,
    pub detail: String,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub items: Vec<Item>,
    pub notes: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct Totals {
    pub episodes: usize,
    pub series: usize,
    /// The series the next stream goes to, and its next number.
    pub next: Option<(String, u32)>,
}

/// What the browser shows and does.
pub trait Backend {
    /// The list for `q`. `deep` also searches by meaning (slow). `target` is the item the
    /// actions list is for.
    fn search(&mut self, q: &Query, deep: bool, target: Option<&Item>) -> Result<Outcome, String>;
    /// The side pane for an item.
    fn preview(&mut self, item: &Item) -> String;
    /// A page to read in the pager: `description`, `transcript`, `digest` or `hit`.
    fn page(&mut self, item: &Item, what: &str) -> Result<String, String>;
    /// Values a filter can take, for completion (`series`, `in`).
    fn values(&mut self, key: &str, prefix: &str) -> Vec<Suggestion>;
    fn totals(&mut self) -> Totals;
    /// The warning to show before `action`.
    fn warn(&mut self, action: &Action) -> String;
    fn act(&mut self, action: &Action) -> Result<String, String>;
    /// The arguments of an `aftercast` run of `args` (home and config included).
    fn cli(&self, args: &[String]) -> Vec<String>;
}

// ---------------------------------------------------------------------------------------
// Filters

pub enum Values {
    Fixed(&'static [(&'static str, &'static str)]),
    /// Asked of the backend.
    Asked,
}

pub struct FilterDef {
    pub key: &'static str,
    pub scopes: &'static [Scope],
    pub help: &'static str,
    pub example: &'static str,
    pub values: Values,
}

pub const DAYS: &[(&str, &str)] = &[
    ("today", ""),
    ("yesterday", ""),
    ("7d", "the last 7 days"),
    ("2w", "the last 2 weeks"),
    ("1m", "the last 30 days"),
];

pub const KINDS: &[(&str, &str)] = &[
    ("spoken", "what you said"),
    ("chat", "chat messages"),
    ("question", "questions viewers queued"),
    ("typed", "text you typed"),
    ("shell", "shell commands"),
    ("screen", "text read from the screen"),
    ("commit", "git commits"),
    ("chapter", "your checkpoints"),
    ("note", "your notes"),
    ("quest", "quest changes"),
];

pub const FILTERS: &[FilterDef] = &[
    FilterDef {
        key: "series",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "only this series",
        example: "series:rdd",
        values: Values::Asked,
    },
    FilterDef {
        key: "kind",
        scopes: &[Scope::Everything],
        help: "only these kinds of passage (comma separated)",
        example: "kind:chat,question",
        values: Values::Fixed(KINDS),
    },
    FilterDef {
        key: "since",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "from this day on",
        example: "since:2w",
        values: Values::Fixed(DAYS),
    },
    FilterDef {
        key: "until",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "up to this day",
        example: "until:2026-11-20",
        values: Values::Fixed(DAYS),
    },
    FilterDef {
        key: "in",
        scopes: &[Scope::Everything],
        help: "only inside one session",
        example: "in:2026-11-19_ep001",
        values: Values::Asked,
    },
    FilterDef {
        key: "by",
        scopes: &[Scope::Everything],
        help: "how to search (Ctrl-S adds meaning)",
        example: "by:meaning",
        values: Values::Fixed(&[
            ("words", "names and exact words (instant)"),
            ("meaning", "by meaning (starts a model)"),
            ("all", "words and meaning merged"),
        ]),
    },
    FilterDef {
        key: "status",
        scopes: &[Scope::Sessions],
        help: "sessions in this state",
        example: "status:posted",
        values: Values::Fixed(&[
            ("created", "made, never started"),
            ("live", "streaming now"),
            ("ended", "stream over"),
            ("finalized", "description pushed, over"),
            ("posted", "post-processed"),
        ]),
    },
    FilterDef {
        key: "steps",
        scopes: &[Scope::Sessions],
        help: "how far the after-stream steps got",
        example: "steps:none",
        values: Values::Fixed(&[
            ("none", "nothing run yet"),
            ("post", "post has run"),
            ("clips", "clips were suggested"),
            ("render", "something was rendered"),
            ("failed", "a stage failed"),
        ]),
    },
    FilterDef {
        key: "rehearse",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "include rehearse sessions",
        example: "rehearse:yes",
        values: Values::Fixed(&[("yes", "show them")]),
    },
    FilterDef {
        key: "sort",
        scopes: &[Scope::Sessions],
        help: "order of the list",
        example: "sort:length",
        values: Values::Fixed(&[
            ("date", "newest first"),
            ("length", "longest first"),
            ("name", "by folder name"),
        ]),
    },
];

pub fn filter_def(key: &str) -> Option<&'static FilterDef> {
    FILTERS.iter().find(|f| f.key == key)
}

/// Splits the prompt into its list, filters and words.
pub fn parse(input: &str) -> Query {
    let (scope, rest) = match input.chars().next() {
        Some('@') => (Scope::Sessions, &input[1..]),
        Some('#') => (Scope::Series, &input[1..]),
        Some('>') => (Scope::Actions, &input[1..]),
        _ => (Scope::Everything, input),
    };
    let mut words = Vec::new();
    let mut filters = Vec::new();
    for tok in rest.split_whitespace() {
        match tok.split_once(':') {
            Some((k, v)) if filter_def(k).is_some() && !v.is_empty() => {
                filters.push((k.to_owned(), v.to_owned()));
            }
            _ => words.push(tok),
        }
    }
    Query {
        scope,
        text: words.join(" "),
        filters,
    }
}
