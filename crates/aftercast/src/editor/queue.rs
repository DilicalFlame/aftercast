//! The exports of a project: taken as they come, several made at once.

use super::*;

#[derive(Deserialize)]
pub(super) struct VideosExportReq {
    /// Only these; none: every video that is new or changed.
    #[serde(default)]
    pub(super) ids: Vec<String>,
    /// As what; else what YouTube takes.
    #[serde(default)]
    pub(super) ask: ac_render::export::Ask,
    /// These after them, each whole and as YouTube takes it.
    #[serde(default)]
    pub(super) with: Vec<String>,
}

/// How many videos are encoded at once.
// ponytail: fixed; a setting if a card allows fewer sessions or the filters starve.
pub(super) const AT_ONCE: usize = 3;

/// Renders the videos, as `aftercast render` does, several at once. Asked again while it
/// runs, it takes the new ones into the same batch. One that fails does not stop the others.
pub(super) async fn export_videos(
    State(app): State<Arc<App>>,
    Json(req): Json<VideosExportReq>,
) -> Api {
    let mut ids = req.ids;
    if ids.is_empty() {
        ids = load_videos(&app.ctx().map_err(refuse)?)
            .items
            .into_iter()
            .map(|i| i.id)
            .collect();
    }
    let (ask, with) = (req.ask, req.with);
    let add = move |job: &mut Job, ids: &[String]| {
        let plain = Default::default();
        let first = ids.iter().map(|id| (id, &ask));
        for (id, ask) in first.chain(with.iter().map(|id| (id, &plain))) {
            if !job.batch.iter().any(|e| &e.id == id && e.open()) {
                job.batch.retain(|e| &e.id != id);
                job.batch.push(Entry::new(id, ask.clone()));
            }
        }
    };
    {
        let mut job = app.job();
        if job.running && job.kind == "videos" && !job.closed {
            add(&mut job, &ids);
            return Ok(Json(json!(*job)));
        }
    }
    let worker = Arc::clone(&app);
    let (go, gate) = std::sync::mpsc::channel::<()>();
    let started = app.start("videos", move |_| {
        // The batch is filled in first.
        let _ = gate.recv();
        export_batch(&worker)
    })?;
    let mut job = app.job();
    add(&mut job, &ids);
    drop(go);
    let _ = started;
    Ok(Json(json!(*job)))
}

/// What a video is encoded from: what the timeline's clips play, and the made video where it
/// had to be made again. Shared by the videos made together, the last one removes its files.
pub(super) type Made = Arc<HashMap<String, ac_render::Made>>;

/// Takes the batch's videos as they come. The pictures of all those waiting are made in one
/// go ([`prepare_videos`]), then they are encoded [`AT_ONCE`] at a time, while the pictures
/// of any asked for since are made.
pub(super) fn export_batch(app: &Arc<App>) -> std::result::Result<(), String> {
    let ready: Mutex<VecDeque<(String, Made)>> = Mutex::default();
    let asked = |id: &str| {
        let job = app.job();
        let e = job.batch.iter().find(|e| e.id == id);
        e.map(|e| e.ask.clone()).unwrap_or_default()
    };
    let stopped = || app.stop.load(Ordering::Relaxed);
    std::thread::scope(|scope| {
        let mut preparing: Option<std::thread::ScopedJoinHandle<'_, ()>> = None;
        loop {
            if preparing.as_ref().is_some_and(|t| t.is_finished()) {
                preparing = None;
            }
            let mut queue = ready.lock().unwrap_or_else(PoisonError::into_inner);
            let mut job = app.job();
            if stopped() {
                queue.clear();
                for e in job
                    .batch
                    .iter_mut()
                    .filter(|e| e.state != "making" && e.open())
                {
                    e.state = "stopped";
                }
            }
            // Those asked for alike go together.
            let first = job.batch.iter().find(|e| e.state == "waiting");
            let ask = first.map(|e| e.ask.clone()).unwrap_or_default();
            let waiting: Vec<String> = job
                .batch
                .iter()
                .filter(|e| e.state == "waiting" && e.ask == ask)
                .map(|e| e.id.clone())
                .collect();
            if preparing.is_none() && !waiting.is_empty() {
                for e in job.batch.iter_mut().filter(|e| e.state == "waiting") {
                    e.state = "preparing";
                }
                let ready = &ready;
                preparing = Some(scope.spawn(move || {
                    let run = std::panic::AssertUnwindSafe(|| prepare_videos(app, &waiting, ask));
                    let made = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                        Err("it crashed: see the log in the project's derived/logs".into())
                    });
                    match made {
                        Ok(made) => ready
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend(waiting.into_iter().map(|id| (id, Arc::clone(&made)))),
                        Err(why) => {
                            for id in waiting {
                                ended(app, &id, Err(why.clone()));
                            }
                        }
                    }
                }));
            }
            let making = job.batch.iter().filter(|e| e.state == "making").count();
            if making < AT_ONCE
                && let Some((id, made)) = queue.pop_front()
            {
                if let Some(e) = job.batch.iter_mut().find(|e| e.id == id) {
                    e.state = "making";
                }
                scope.spawn(move || {
                    let run =
                        std::panic::AssertUnwindSafe(|| export_one(app, &id, asked(&id), &made));
                    let done = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                        Err("it crashed: see the log in the video's folder".into())
                    });
                    for slices in Arc::into_inner(made).into_iter().flatten() {
                        if let Some(slices) = slices.1.slices {
                            slices.remove();
                        }
                    }
                    ended(app, &id, done);
                });
            } else if preparing.is_none() && !job.batch.iter().any(Entry::open) {
                job.closed = true;
                break;
            }
            drop((job, queue));
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    let failed: Vec<String> = app
        .job()
        .batch
        .iter()
        .filter_map(|e| e.error.clone())
        .collect();
    if stopped() {
        Err(tool::STOPPED.into())
    } else if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n"))
    }
}

/// Changes the batch's entry of `id`; the job's one bar is how far the whole batch is.
pub(super) fn entry(app: &App, id: &str, change: impl FnOnce(&mut Entry)) {
    let mut job = app.job();
    if let Some(e) = job.batch.iter_mut().find(|e| e.id == id) {
        change(e);
    }
    let sum: f64 = job.batch.iter().map(|e| e.fraction).sum();
    job.fraction = sum / job.batch.len().max(1) as f64;
}

pub(super) fn ended(app: &App, id: &str, done: std::result::Result<(), String>) {
    let stopped = app.stop.load(Ordering::Relaxed);
    entry(app, id, |e| {
        e.fraction = 1.0;
        e.state = match &done {
            Ok(()) => "done",
            Err(_) if stopped => "stopped",
            Err(_) => "failed",
        };
        e.error = done.err().filter(|_| !stopped);
    });
}

/// How much of a video's bar is its pictures, when they have to be made; the rest is its
/// encode.
pub(super) const PICTURES: f64 = 0.5;

/// A made video that is small, or from before the timeline changed, is made again where
/// the videos `ids` cut from it, and nowhere else.
pub(super) fn prepare_videos(
    app: &Arc<App>,
    ids: &[String],
    ask: ac_render::export::Ask,
) -> std::result::Result<Made, String> {
    let mut ctx = app.ctx()?;
    ctx.stop = Some(Arc::clone(&app.stop));
    let (tell, mine) = (Arc::clone(app), ids.to_vec());
    ctx.on_progress = Some(Box::new(move |_, fraction| {
        for id in &mine {
            entry(&tell, id, |e| {
                e.fraction = e.fraction.max(fraction * PICTURES)
            });
        }
    }));
    let plan = crate::export::plan(&app.home, &ctx, &ids[0], ask)?;
    plan.asked(&mut ctx);
    crate::board_cmd::made_for(&app.home, &mut ctx, ids, Some(&plan)).map(Arc::new)
}

pub(super) fn export_one(
    app: &Arc<App>,
    id: &str,
    ask: ac_render::export::Ask,
    made: &Made,
) -> std::result::Result<(), String> {
    let mut ctx = app.ctx()?;
    ctx.stop = Some(Arc::clone(&app.stop));
    let (tell, mine) = (Arc::clone(app), id.to_owned());
    let sliced = made.values().any(|m| m.slices.is_some());
    let from = if sliced { PICTURES } else { 0.0 };
    ctx.on_progress = Some(Box::new(move |_, fraction| {
        let at = from + (1.0 - from) * fraction;
        entry(&tell, &mine, |e| e.fraction = e.fraction.max(at));
    }));
    let plan = crate::export::plan(&app.home, &ctx, id, ask)?;
    plan.asked(&mut ctx);
    let opts = ac_render::Options {
        ids: vec![id.to_owned()],
        dry_run: false,
        force: false,
        // As the page's preview shows them: on the picture. (`aftercast render` goes by
        // `render.keys_overlay` and `render.captions`.)
        keys: config::KeysOverlay::Burn,
        captions: config::Captions::Burn,
        made: made.as_ref().clone(),
        export: Some(plan),
    };
    for (c, outcome) in ac_render::run(&mut ctx, &opts)? {
        if let ac_render::Outcome::Failed(why) = outcome {
            return Err(format!("{}: {why}", c.item.title));
        }
    }
    Ok(())
}
