//! What the search screen shows and does, over what was found.

use super::*;

pub(super) struct Browse {
    pub(super) home: Home,
    pub(super) config_path: PathBuf,
    pub(super) config: Config,
}

use crate::browse::{
    Action as A, CommandRow as BrowseCommand, Item as I, Query as BrowseQuery, Run as R,
    Scope as BrowseScope,
};

impl Browse {
    pub(super) fn session(&self, name: &str) -> Option<Session> {
        Session::list(&self.home, &self.config)
            .into_iter()
            .find(|s| s.name() == name)
    }

    pub(super) fn infos(
        &self,
        f: &crate::sessions_view::Filter,
    ) -> Vec<crate::sessions_view::SessionInfo> {
        crate::sessions_view::list(&self.home, &self.config, f).unwrap_or_default()
    }

    pub(super) fn row(s: &crate::sessions_view::SessionInfo) -> crate::browse::SessionRow {
        crate::browse::SessionRow {
            length: s.length(),
            steps: s.steps(),
            name: s.name.clone(),
            date: s.date.clone(),
            series: s.series.clone(),
            status: s.status.clone(),
            title: s.title.clone(),
            rehearse: s.rehearse,
            path: s.dir.display().to_string(),
        }
    }

    pub(super) fn series_rows(&self) -> Vec<crate::browse::SeriesRow> {
        let state = State::load(&self.home.state_file()).unwrap_or_default();
        let current = state.series_current(&self.config).slug;
        state
            .series_list(&self.config)
            .into_iter()
            .map(|s| {
                let eps = Session::of_series(&self.home, &self.config, &state, &s.slug);
                let secs: f64 = eps
                    .iter()
                    .filter_map(|e| crate::sessions_view::duration(&e.dir))
                    .sum();
                crate::browse::SeriesRow {
                    current: s.slug == current,
                    episodes: eps.len(),
                    length: ac_core::time::hms(secs),
                    next: s.next_episode,
                    slug: s.slug,
                    name: s.name,
                }
            })
            .collect()
    }

    /// The actions that make sense for `target` (or the library as a whole).
    pub(super) fn actions(&self, target: Option<&I>) -> Vec<BrowseCommand> {
        let cmd = |title: &str, detail: &str, run: R| BrowseCommand {
            title: title.into(),
            detail: detail.into(),
            run,
        };
        let mut out = Vec::new();
        let session = match target {
            Some(I::Session(s)) => Some(s.name.clone()),
            Some(I::Hit(h)) => Some(h.session.clone()),
            _ => None,
        };
        if let Some(I::Hit(_)) = target {
            out.push(cmd(
                "Read around the hit",
                "the passages near it, in the pager",
                R::Page("hit".into()),
            ));
        }
        if let Some(name) = &session {
            let path = self
                .session(name)
                .map(|s| s.dir.display().to_string())
                .unwrap_or_default();
            let series = self
                .infos(&crate::sessions_view::Filter {
                    rehearse: true,
                    ..Default::default()
                })
                .into_iter()
                .find(|i| i.name == *name)
                .map(|i| i.series);
            out.push(cmd(
                "Read the description",
                "as YouTube will show it",
                R::Page("description".into()),
            ));
            out.push(cmd(
                "Read the transcript",
                "everything said",
                R::Page("transcript".into()),
            ));
            out.push(cmd(
                "Read the digest",
                "derived/index.md, what Claude reads first",
                R::Page("digest".into()),
            ));
            out.push(cmd(
                "Run post",
                "transcript, frames, screen text, digest, search index",
                R::External(vec!["post".into(), name.clone()]),
            ));
            out.push(cmd(
                "Render the clips",
                "the suggested clips, shorts and topic videos",
                R::External(vec!["render".into(), name.clone()]),
            ));
            out.push(cmd(
                "Make search vectors",
                "so it can be found by meaning",
                R::External(vec![
                    "library".into(),
                    "embed".into(),
                    "--session".into(),
                    name.clone(),
                ]),
            ));
            out.push(cmd("Open the folder", &path, R::Folder(path.clone())));
            if let Some(slug) = series {
                out.push(cmd(
                    "Use its series for the next stream",
                    &slug,
                    R::Do(A::UseSeries(slug.clone())),
                ));
            }
            out.push(cmd(
                "Delete this session",
                "its folder, with a warning first",
                R::Ask(A::DeleteSession(name.clone())),
            ));
        }
        if let Some(I::Series(s)) = target {
            out.push(cmd(
                "Use for the next stream",
                &s.slug,
                R::Do(A::UseSeries(s.slug.clone())),
            ));
            out.push(cmd(
                "Delete all its episodes",
                "numbering starts over; type its name to confirm",
                R::Ask(A::PruneSeries {
                    slug: s.slug.clone(),
                    drop: false,
                }),
            ));
            out.push(cmd(
                "Delete the episodes and forget the series",
                "type its name to confirm",
                R::Ask(A::PruneSeries {
                    slug: s.slug.clone(),
                    drop: true,
                }),
            ));
        }
        out.push(cmd(
            "New series",
            "make one and use it for the next stream",
            R::NewSeries,
        ));
        if session.is_none() && !matches!(target, Some(I::Series(_))) {
            for s in self.series_rows() {
                out.push(cmd(
                    &format!("Use series {}", s.slug),
                    &s.name,
                    R::Do(A::UseSeries(s.slug.clone())),
                ));
            }
        }
        out
    }
}

impl crate::browse::Backend for Browse {
    fn search(
        &mut self,
        q: &BrowseQuery,
        deep: bool,
        target: Option<&I>,
    ) -> std::result::Result<crate::browse::Outcome, String> {
        let day = |k: &str| q.filter(k).map(str::to_owned);
        let mut out = crate::browse::Outcome::default();
        match q.scope {
            BrowseScope::Everything => {
                let mode = match q.filter("by") {
                    Some("words") => Mode::Words,
                    Some("meaning") => Mode::Meaning,
                    Some("all") => Mode::All,
                    _ if deep => Mode::All,
                    _ => Mode::Fast,
                };
                let r = search(
                    &self.home,
                    &self.config,
                    &Search {
                        query: q.text.clone(),
                        series: day("series"),
                        since: day("since"),
                        until: day("until"),
                        kinds: q
                            .filter("kind")
                            .map(|k| k.split(',').map(str::to_owned).collect())
                            .unwrap_or_default(),
                        mode,
                        limit: 60,
                        session: day("in"),
                        rehearse: q.filter("rehearse").is_some(),
                        no_sync: true,
                    },
                )
                .map_err(|e| e.to_string())?;
                out.notes = r.notes;
                let all = self.infos(&crate::sessions_view::Filter {
                    rehearse: true,
                    ..Default::default()
                });
                for s in r.sessions {
                    if let Some(i) = all.iter().find(|i| i.name == s.name) {
                        out.items.push(I::Session(Self::row(i)));
                    }
                }
                for p in r.passages {
                    out.items.push(I::Hit(crate::browse::Row {
                        kind: p.kind.clone(),
                        session: p.session.clone(),
                        when: ac_core::time::hms(p.start),
                        who: p.who.clone(),
                        text: p.text.clone(),
                        how: how(&p).into(),
                    }));
                }
            }
            BrowseScope::Sessions => {
                let f = crate::sessions_view::Filter {
                    series: day("series"),
                    since: day("since"),
                    until: day("until"),
                    status: day("status"),
                    rehearse: q.filter("rehearse").is_some(),
                };
                let mut infos = crate::sessions_view::list(&self.home, &self.config, &f)
                    .map_err(|e| e.to_string())?;
                if let Some(steps) = q.filter("steps") {
                    infos.retain(|i| match steps {
                        "none" => i.steps().is_empty(),
                        "post" => i.processed,
                        "clips" => i.has_suggestions,
                        "render" => i.rendered,
                        "failed" => i.stage_failed.is_some(),
                        _ => true,
                    });
                }
                if !q.text.is_empty() {
                    let mut scored: Vec<_> = infos
                        .into_iter()
                        .filter_map(|i| {
                            let hay =
                                format!("{} {} {} {}", i.title, i.name, i.series_name, i.series);
                            fuzzy(&q.text, &hay).map(|sc| (sc, i))
                        })
                        .collect();
                    scored.sort_by(|a, b| b.0.cmp(&a.0));
                    infos = scored.into_iter().map(|(_, i)| i).collect();
                }
                match q.filter("sort") {
                    Some("length") => infos.sort_by(|a, b| {
                        b.duration_s
                            .unwrap_or(0.0)
                            .total_cmp(&a.duration_s.unwrap_or(0.0))
                    }),
                    Some("name") => infos.sort_by(|a, b| a.name.cmp(&b.name)),
                    _ => {}
                }
                out.items = infos.iter().map(|i| I::Session(Self::row(i))).collect();
            }
            BrowseScope::Series => {
                out.items = self
                    .series_rows()
                    .into_iter()
                    .filter(|s| {
                        q.text.is_empty()
                            || fuzzy(&q.text, &format!("{} {}", s.slug, s.name)).is_some()
                    })
                    .map(I::Series)
                    .collect();
            }
            BrowseScope::Actions => {
                let mut scored: Vec<(i32, BrowseCommand)> = self
                    .actions(target)
                    .into_iter()
                    .filter_map(|c| {
                        if q.text.is_empty() {
                            return Some((0, c));
                        }
                        // The title counts for more than the words around it.
                        let sc = fuzzy(&q.text, &c.title)
                            .map(|s| s + 100)
                            .or_else(|| fuzzy(&q.text, &c.detail))?;
                        Some((sc, c))
                    })
                    .collect();
                scored.sort_by(|a, b| b.0.cmp(&a.0));
                out.items = scored.into_iter().map(|(_, c)| I::Command(c)).collect();
            }
        }
        Ok(out)
    }

    fn preview(&mut self, item: &I) -> String {
        match item {
            I::Hit(h) => ac_library::Library::open(&self.home)
                .ok()
                .and_then(|lib| lib.session_passages(&h.session).ok())
                .map_or_else(String::new, |all| {
                    let at = all
                        .iter()
                        .position(|p| {
                            p.kind == h.kind
                                && ac_core::time::hms(p.start) == h.when
                                && p.text == h.text
                        })
                        .unwrap_or(0);
                    let hit = &all.get(at).cloned();
                    match hit {
                        Some(f) => context(&self.home, f, 2).unwrap_or_default(),
                        None => String::new(),
                    }
                }),
            I::Session(s) => crate::sessions_view::detail(&self.home, &self.config, &s.name),
            I::Series(s) => {
                let state = State::load(&self.home.state_file()).unwrap_or_default();
                let mut t = format!(
                    "{}\n\nslug     {}\nepisodes {}\nlength   {}\nnext     #{}\n",
                    s.name, s.slug, s.episodes, s.length, s.next
                );
                if s.current {
                    t.push_str("\nthe next stream goes here\n");
                }
                t.push('\n');
                for e in Session::of_series(&self.home, &self.config, &state, &s.slug)
                    .iter()
                    .rev()
                    .take(14)
                {
                    t.push_str(&format!(
                        "{}  {}\n",
                        short_name(&e.name()),
                        e.meta.title_at_start.as_deref().unwrap_or("")
                    ));
                }
                t
            }
            I::Command(c) => format!("{}\n\n{}\n\nEnter runs it.", c.title, c.detail),
            I::Menu(_) => String::new(),
        }
    }

    fn page(&mut self, item: &I, what: &str) -> std::result::Result<String, String> {
        let name = match item {
            I::Session(s) => s.name.clone(),
            I::Hit(h) => h.session.clone(),
            _ => return Err("nothing to read here".into()),
        };
        if what == "hit" {
            let I::Hit(h) = item else {
                return Err("not a hit".into());
            };
            let lib = Library::open(&self.home).map_err(|e| e.to_string())?;
            let all = lib.session_passages(&name)?;
            let f = all
                .into_iter()
                .find(|p| {
                    p.kind == h.kind && ac_core::time::hms(p.start) == h.when && p.text == h.text
                })
                .ok_or("the hit is gone; search again")?;
            return context(&self.home, &f, 40).map_err(|e| e.to_string());
        }
        let dir = self
            .session(&name)
            .map(|s| s.dir)
            .ok_or_else(|| format!("{name}: not found"))?;
        match what {
            "description" => crate::template_cmd::description(&self.home, &self.config, &name)
                .map_err(|e| e.to_string()),
            "transcript" => std::fs::read_to_string(dir.join("derived/transcript.txt"))
                .map_err(|_| "no transcript yet: run post".to_owned()),
            _ => std::fs::read_to_string(dir.join("derived/index.md"))
                .map_err(|_| "no digest yet: run post".to_owned()),
        }
    }

    fn values(&mut self, key: &str, prefix: &str) -> Vec<crate::browse::Suggestion> {
        let p = prefix.to_lowercase();
        match key {
            "series" => self
                .series_rows()
                .into_iter()
                .filter(|s| s.slug.starts_with(&p) || s.name.to_lowercase().starts_with(&p))
                .map(|s| crate::browse::Suggestion {
                    detail: format!("{} episodes, {}", s.episodes, s.name),
                    value: s.slug,
                })
                .collect(),
            "in" => self
                .infos(&crate::sessions_view::Filter {
                    rehearse: true,
                    ..Default::default()
                })
                .into_iter()
                .filter(|s| s.name.to_lowercase().contains(&p))
                .take(10)
                .map(|s| crate::browse::Suggestion {
                    detail: s.title,
                    value: s.name,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn totals(&mut self) -> crate::browse::Totals {
        let series = self.series_rows();
        crate::browse::Totals {
            episodes: series.iter().map(|s| s.episodes).sum(),
            series: series.len(),
            next: series
                .iter()
                .find(|s| s.current)
                .map(|s| (s.name.clone(), s.next)),
        }
    }

    fn warn(&mut self, action: &A) -> String {
        let state = State::load(&self.home.state_file()).unwrap_or_default();
        match action {
            A::DeleteSession(name) => self.session(name).map_or_else(
                || format!("{name}: not found"),
                |s| crate::series_cmd::delete_warning(&s),
            ),
            A::PruneSeries { slug, drop } => match state.series_find(&self.config, slug) {
                Some(s) => {
                    crate::series_cmd::prune_warning(&self.home, &self.config, &state, &s, *drop)
                }
                None => format!("no series {slug}"),
            },
            _ => String::new(),
        }
    }

    fn act(&mut self, action: &A) -> std::result::Result<String, String> {
        let state_path = self.home.state_file();
        let mut state = State::load(&state_path).map_err(|e| e.to_string())?;
        let reply = match action {
            A::DeleteSession(name) => {
                let s = self
                    .session(name)
                    .ok_or_else(|| format!("{name}: not found"))?;
                s.remove(&self.home, &self.config)
                    .map_err(|e| e.to_string())?;
                format!("deleted {name}")
            }
            A::UseSeries(slug) => {
                let s = state
                    .series_find(&self.config, slug)
                    .ok_or_else(|| format!("no series {slug}"))?;
                state.current_series = Some(s.slug.clone());
                state.save(&state_path).map_err(|e| e.to_string())?;
                format!("the next stream goes to {} ({})", s.slug, s.name)
            }
            A::NewSeries(name) => {
                let s = state.series_add(&self.config, name, None, None)?;
                state.current_series = Some(s.slug.clone());
                state.save(&state_path).map_err(|e| e.to_string())?;
                format!("series {} made and in use", s.slug)
            }
            A::PruneSeries { slug, drop } => {
                let n = Session::prune(&self.home, &self.config, slug, *drop)
                    .map_err(|e| e.to_string())?;
                format!("deleted {n} episodes of {slug}")
            }
        };
        crate::series_cmd::sync_library(&self.home, &self.config);
        Ok(reply)
    }

    fn cli(&self, args: &[String]) -> Vec<String> {
        let mut v = vec![
            "--home".to_owned(),
            self.home.root().display().to_string(),
            "--config".to_owned(),
            self.config_path.display().to_string(),
        ];
        v.extend_from_slice(args);
        v
    }
}
