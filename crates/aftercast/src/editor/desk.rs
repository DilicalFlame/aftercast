//! The editor as the app holds it: open projects, and where a question goes.

use super::*;

/// What `claude --version` says, when Claude Code is installed. Asked beside the start of the
/// app, which does not wait for it: who wants to know does.
pub(super) type Claude = Arc<OnceLock<Option<String>>>;

/// What `claude --version` says; none without Claude Code.
pub(super) fn claude_version() -> Option<String> {
    std::process::Command::new("claude")
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

pub(super) fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/api/projects", get(projects).post(new_project))
        .route("/api/projects/delete", post(delete_project))
        .route("/api/open", post(open_project))
        .route(
            "/api/clips",
            post(add_clip).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/clips/remove", post(remove_clip))
        .route("/api/hear", post(hear_again))
        .route(
            "/api/assistant",
            get(chat).post(ask).layer(DefaultBodyLimit::max(64 << 20)),
        )
        .route("/media/chat/{name}", get(chat_picture))
        .route("/api/chats", get(chats).post(set_chats))
        .route("/api/project", get(project))
        .route("/api/project/whole", get(whole))
        .route("/api/peaks", get(peaks))
        .route("/api/job", get(job))
        .route("/api/stop", post(stop))
        .route("/api/lines/undo", post(lines_undo))
        .route("/api/settings", get(settings).post(set_settings))
        .route("/api/keys", post(set_keys))
        .route("/api/cut", post(cut))
        .route("/api/fillers/kept", post(fillers_kept))
        .route("/api/cut/to", post(cut_to))
        .route("/api/timelines", post(add_film))
        .route("/api/undo", post(undo))
        .route("/api/history", get(steps).post(history))
        .route("/api/history/to", post(history_to))
        .route("/api/loudness", post(loudness))
        .route("/api/pauses", post(pauses))
        .route("/api/pause", post(pause))
        .route("/api/split", post(split))
        .route("/api/spell", post(spell_word))
        .route("/api/spell/check", post(spell_check))
        .route("/api/prepare", post(prepare))
        .route("/api/steps/keep", post(keep_steps))
        .route("/api/export", post(export))
        .route("/api/videos", get(videos).post(set_video))
        .route("/api/videos/many", post(set_many))
        .route("/api/line", post(set_line))
        .route("/api/prompts", get(prompts).post(set_prompts))
        .route("/api/publish", get(publish))
        .route("/api/publish/chapter", post(set_chapter))
        .route("/api/publish/offset", post(set_offset))
        .route("/api/publish/calibrate", post(calibrate))
        .route("/api/publish/readme", post(set_readme))
        .route("/api/publish/push", post(push_description))
        .route("/api/videos/export", post(export_videos))
        .route("/api/jobs", get(jobs).post(change_jobs))
        .route("/api/jobs/add", post(add_jobs))
        .route("/api/jobs/presets", get(kinds))
        .route("/api/videos/burned", get(video_burned))
        .route("/media/video", get(video))
        .route("/media/scrub", get(scrub))
        .route("/api/picture", post(make_picture))
        .route("/media/video/{id}", get(video_out))
        .route("/media/last/{id}", get(last_out))
        .route("/media/thumb/{id}", get(video_thumb))
        .route("/font/{name}", get(font))
        .route("/media/audio", get(audio))
        .route("/media/cover", get(cover_file))
        .route("/media/out", get(out_file))
        .route("/api/out", post(exported))
        .merge(actions::routes())
        .merge(assets::routes())
        .merge(elements::routes())
        .merge(motion::routes())
        .merge(prefs::routes())
        .merge(media::routes())
        .merge(seq::routes())
        .merge(find::routes())
        .merge(export::routes())
        .merge(exchange::routes())
        .merge(check::routes())
        .merge(who::routes())
        .merge(languages::routes())
        .merge(models::routes())
        .merge(sound::routes())
        .merge(shelf::routes())
        .merge(start::routes())
        .merge(versions::routes())
        .layer(middleware::from_fn_with_state(app.clone(), remember))
        .layer(middleware::from_fn(guard))
        .with_state(app)
}

/// The editor inside the desktop app: no port, and a state of its own for every project, so
/// each tab has its job, its undo and its assistant. `/p/<project>/...` is that project's
/// page and API; everything else is the shelf, which lists and makes projects.
pub struct Desk {
    pub(super) home: Home,
    pub(super) config_path: PathBuf,
    pub(super) claude: Claude,
    pub(super) open: Open,
    pub(super) shelf: Router,
}

impl Desk {
    pub fn new(home: &Home, config_path: &Path) -> Self {
        let (claude, open) = (Claude::default(), Open::default());
        let ask = Arc::clone(&claude);
        std::thread::spawn(move || ask.get_or_init(claude_version).is_some());
        let shelf = App::new(home, config_path, None, claude.clone(), Arc::clone(&open));
        assets::watch(&shelf);
        Self {
            home: home.clone(),
            config_path: config_path.to_path_buf(),
            claude,
            open,
            shelf: router(shelf),
        }
    }

    /// OBS runs as long as the app does, unseen, so that what needs it finds it (`[obs]
    /// launch`). Looks for it on a thread of its own: the window does not wait.
    pub fn start_obs(&self) {
        let (home, path) = (self.home.clone(), self.config_path.clone());
        std::thread::spawn(move || match Config::load(&path) {
            Ok(config) => crate::live::launch(&home, &path, &config.obs),
            Err(e) => tracing::warn!("OBS is not started: {e}"),
        });
    }

    /// Answers one request of the app's page.
    pub async fn call(&self, mut req: Request) -> Response {
        let uri = req.uri();
        let Some(rest) = uri.path().strip_prefix("/p/") else {
            return self.send(self.shelf.clone(), req).await;
        };
        let (name, path) = rest.split_once('/').unwrap_or((rest, ""));
        let query = uri.query().map_or(String::new(), |q| format!("?{q}"));
        // A project's state stays with that project: the shelf lists, makes and deletes.
        if path == "api/open" || path.starts_with("api/projects") {
            return StatusCode::NOT_FOUND.into_response();
        }
        let (film, path) = films::parted(path);
        let (name, target) = (name.to_owned(), format!("/{path}{query}"));
        let app = match self.project(&name) {
            Ok(app) => app,
            Err(e) => return e.into_response(),
        };
        let Ok(target) = target.parse() else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        *req.uri_mut() = target;
        // ponytail: the routes are laid out again for each request, some tens of microseconds;
        // keep the router beside the state if that ever shows.
        films::FILM.scope(film, self.send(router(app), req)).await
    }

    pub(super) async fn send(&self, router: Router, req: Request) -> Response {
        router
            .oneshot(req)
            .await
            .unwrap_or_else(|never| match never {})
    }

    /// The state of project `name`, made when first asked for.
    pub(super) fn project(
        &self,
        name: &str,
    ) -> std::result::Result<Arc<App>, (StatusCode, String)> {
        let shelf = (
            &self.home,
            self.config_path.as_path(),
            &self.claude,
            &self.open,
        );
        App::of(shelf, name)
    }

    /// Goes on with the exports that wait, those asked for before the app was closed and from a
    /// terminal too, for as long as the app runs.
    pub fn work(&self) {
        let app = App::new(
            &self.home,
            &self.config_path,
            None,
            self.claude.clone(),
            Arc::clone(&self.open),
        );
        std::thread::spawn(move || {
            loop {
                queue::wake(&app);
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        });
    }

    #[cfg(test)]
    pub(super) fn others_open(&self) -> Vec<String> {
        self.open.lock().unwrap().keys().cloned().collect()
    }

    /// The projects with work running, and what it is: they hold up an update of the app.
    pub fn busy(&self) -> Vec<(String, &'static str)> {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.iter()
            .filter_map(|(name, app)| {
                [app.job(), app.asked()]
                    .iter()
                    .find(|job| job.running)
                    .map(|job| (name.clone(), busy(&job.kind)))
            })
            .collect()
    }
}
