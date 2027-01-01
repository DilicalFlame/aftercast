//! The series and the number of the episode, in the title.

use super::*;

impl Controller {
    /// `:series`: a session's series fixes its folder, so before the session starts the
    /// draft is dropped (as on quit) and the run starts over in the other series.
    pub(super) async fn switch_series(&mut self, name: &str) {
        let state = State::load(&self.home.state_file()).unwrap_or_default();
        let list = state.series_list(&self.config);
        if name.trim().is_empty() {
            let current = state
                .series_of(&self.config, &self.session.meta.series)
                .slug;
            let names: Vec<String> = list
                .iter()
                .map(|s| {
                    if s.slug == current {
                        format!("{} (here)", s.slug)
                    } else {
                        s.slug.clone()
                    }
                })
                .collect();
            self.notice = Some(format!("series: {}", names.join(", ")));
            return;
        }
        if self.begun || self.resumed || self.rehearse {
            self.notice =
                Some("the series can only be changed on Home, before a new session starts".into());
            return;
        }
        match state.series_find(&self.config, name) {
            Some(s) => {
                self.notice = Some(format!("restarting in {}...", s.name));
                self.restart_series = Some(s.slug);
                Box::pin(self.command(Command::Quit)).await;
            }
            None => self.notice = Some(format!("no series {name:?}; :series lists them")),
        }
    }

    /// `channel.title_mode = "format"`: sets the broadcast title from `title_format` when a new
    /// session starts (one `videos.update`).
    pub(super) async fn apply_title_format(&mut self) {
        if self.config.channel.title_mode != ac_core::config::TitleMode::Format {
            return;
        }
        let (ctx, _) = ac_template::context(&ContextInput {
            config: &self.config,
            meta: &self.session.meta,
            state: &self.state,
            now: self.clock.now_ts(),
            series: Some(&self.series_ctx),
        });
        let title = match self.renderer.render_str(
            "channel.title_format",
            &self.config.channel.title_format,
            &ctx,
        ) {
            Ok(t) => t
                .trim()
                .replace('\n', " ")
                .chars()
                .take(100)
                .collect::<String>(),
            Err(e) => {
                self.notice = Some(format!("title_format: {e}"));
                return;
            }
        };
        if title.is_empty() || title == self.title {
            return;
        }
        let id = self.session.meta.video_id.clone();
        match self.yt.update_title(&id, &title).await {
            Ok(()) => {
                self.title = title.clone();
                self.emit("youtube", EventKind::TitlePushed { title });
            }
            Err(e) => self.notice = Some(format!("title not set: {e}")),
        }
    }

    /// `:find`: the best matches by words in the sessions before this one, as a notice.
    pub(super) fn find_earlier(&mut self, query: &str) {
        let hits = crate::search::search(
            &self.home,
            &self.config,
            &crate::search::Search {
                query: query.to_owned(),
                series: None,
                since: None,
                until: None,
                kinds: Vec::new(),
                mode: crate::search::Mode::Words,
                limit: 30,
                ..Default::default()
            },
        );
        self.notice = Some(match hits {
            Err(e) => format!("find: {e}"),
            Ok(r) => {
                let here = self.session.name();
                let hits: Vec<String> = r
                    .passages
                    .iter()
                    .filter(|p| p.session != here)
                    .take(3)
                    .map(|p| {
                        format!(
                            "{} {} {} {}",
                            p.kind,
                            p.session.get(5..).unwrap_or(&p.session),
                            ac_core::time::hms(p.start),
                            crate::search::one_line(&p.text, 40)
                        )
                    })
                    .collect();
                if hits.is_empty() {
                    format!("find: nothing about {query:?} in earlier sessions")
                } else {
                    format!("find: {}", hits.join(" | "))
                }
            }
        });
    }
}
