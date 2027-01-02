//! The videos made of a project: shorts, clips and topics, their export, and the pictures
//! the page plays meanwhile.

use super::*;

pub(crate) fn load_videos(ctx: &Ctx) -> ac_render::Suggestions {
    let mut list =
        ac_post::read_json(&ctx.dir.join(VIDEOS)).unwrap_or_else(|_| ac_render::Suggestions {
            schema_version: 1,
            session: ctx.session.name(),
            generated_by: None,
            generated_at: None,
            items: Vec::new(),
        });
    ac_render::with_full(ctx, &mut list);
    ac_render::one_framing(&mut list);
    list
}

/// The first file of a rendered video (the video itself), when it was rendered.
pub(super) fn rendered(dir: &Path) -> Option<(ac_render::Meta, PathBuf)> {
    ac_render::exported(dir, true)
}

/// The videos cut from the recording, each checked as the renderer checks it (its ranges
/// moved to word edges and padded) and with where it stands: `new`, `exported`, or
/// `changed` since it was exported.
pub(super) async fn videos(State(app): State<Arc<App>>) -> Api {
    let mut ctx = app.ctx().map_err(refuse)?;
    ctx.place.clone_from(&ctx.dir);
    let list = load_videos(&ctx);
    let tl = match ac_render::Timeline::load(&ctx) {
        Ok(tl) => tl,
        Err(why) => return Ok(Json(json!({ "ready": false, "why": why, "items": [] }))),
    };
    let stale = ac_render::seq::made_stale(&ctx);
    // How far the work on it is changes nothing of what is exported.
    let bare = |i: &ac_render::Item| {
        let mut i = i.clone();
        i.stage = None;
        json!(i)
    };
    // Of sound alone, a video with a timeline of its own is always made anew.
    let sound = ctx.master().is_ok_and(|m| m.width == 0);
    // A video exported while the made one was behind carries what it was made from.
    let made_from = |ctx: &Ctx| {
        (
            ac_render::seq::made_of(&ctx.place),
            ac_render::seq::added(ctx),
        )
    };
    let whole = made_from(&ctx);
    let modified = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    // When the made video in use was made; none: the recording has its own picture.
    let made = modified(ctx.derived("seq/picture.json"));
    let films = ac_render::seq::films::ids(&ctx.dir);
    let items: Vec<Value> = ac_render::check(&list, &ctx.session.name(), &tl, &ctx.config.render)
        .into_iter()
        .map(|c| {
            let dir = ac_render::out_dir(&ctx.dir, &c.item);
            let done = rendered(&dir);
            let own = films.contains(&c.item.id);
            let ((now, timeline), redraw) = match own {
                true => {
                    let place = ac_render::seq::films::place(&ctx.dir, &c.item.id);
                    ctx.at(place, |ctx| {
                        let none = !ctx.made("seq/picture.json").is_file();
                        let old = sound && (none || ac_render::seq::picture_stale(ctx));
                        (made_from(ctx), old)
                    })
                }
                false => (whole.clone(), false),
            };
            // Words fixed since: the captions it was exported with are no longer these.
            let said = |m: &ac_render::Meta| {
                !m.outputs.iter().any(|o| o == "captions.srt")
                    || fs::read_to_string(dir.join("captions.srt"))
                        .is_ok_and(|was| was == ac_render::captions_srt(&tl, &c))
            };
            let state = match &done {
                Some((m, _))
                    if bare(&m.item) == bare(&c.item)
                        && json!(m.ranges) == json!(c.cuts)
                        && said(m)
                        && (m.timeline.as_ref() == Some(&now)
                            || (!(if own { sound } else { stale })
                                && m.timeline == timeline
                                && made <= modified(dir.join("meta.json")))) =>
                {
                    "exported"
                }
                Some(_) => "changed",
                None => "new",
            };
            json!({
                "item": c.item,
                "cuts": c.cuts,
                "length": c.out_len(),
                "warnings": c.warnings,
                "errors": c.errors,
                "state": state,
                "own": own,
                "redraw": redraw,
                "folder": dir,
                "file": done.as_ref().map(|(_, f)| f),
                "thumb": dir.join("thumb.jpg").exists(),
            })
        })
        .collect();
    Ok(Json(json!({
        "ready": true,
        "stale": stale,
        "redraw": ac_render::seq::picture_stale(&ctx),
        "picture": ctx.shown().is_ok_and(|m| m.width > 0),
        "aspect": ctx
            .shown()
            .ok()
            .filter(|m| m.height > 0)
            .map(|m| f64::from(m.width) / f64::from(m.height)),
        "duration": tl.duration,
        "short_max_s": ctx.config.render.short_max_s,
        "by": list.generated_by,
        "items": items,
    })))
}

#[derive(Deserialize)]
pub(super) struct BurnedReq {
    pub(super) id: String,
}

/// What an export burns over the video `id`: its captions and the keys pressed, in the
/// video's own time, for the preview to show.
pub(super) async fn video_burned(State(app): State<Arc<App>>, Query(req): Query<BurnedReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let tl = ac_render::Timeline::load(&ctx).map_err(refuse)?;
    let list = load_videos(&ctx);
    let c = ac_render::check(&list, &ctx.session.name(), &tl, &ctx.config.render)
        .into_iter()
        .find(|c| c.item.id == req.id)
        .ok_or_else(|| refuse(format!("no video {}", req.id)))?;
    Ok(Json(json!(ac_render::burned(&ctx, &c, &tl))))
}

#[derive(Deserialize)]
pub(super) struct VideoReq {
    /// The video to keep: with an id it takes the place of the one that has it, without one
    /// it is new. Its slug follows its title.
    pub(super) item: Option<ac_render::Item>,
    /// The id of a video to take away; its exported files go to `.trash/videos`.
    pub(super) remove: Option<String>,
}

pub(super) async fn set_video(State(app): State<Arc<App>>, Json(req): Json<VideoReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let mut list = load_videos(&ctx);
    if req.remove.as_deref() == Some(ac_render::FULL) {
        return Err(refuse("the full video is the project itself"));
    }
    if let Some(id) = req.remove {
        let Some(at) = list.items.iter().position(|i| i.id == id) else {
            return Err(refuse(format!("no video {id}")));
        };
        let gone = list.items.remove(at);
        let dir = ac_render::out_dir(&ctx.dir, &gone);
        if dir.exists() {
            let keep = ctx.dir.join(".trash/videos");
            fs::create_dir_all(&keep).map_err(refuse)?;
            let to = keep.join(dir.file_name().unwrap_or_default());
            let _ = fs::remove_dir_all(&to);
            fs::rename(&dir, &to).map_err(refuse)?;
        }
        films::trash(&ctx.dir, &id).map_err(refuse)?;
    }
    if let Some(mut item) = req.item {
        if item.title.trim().is_empty() {
            return Err(refuse("a video needs a title"));
        }
        if item.kind == ac_render::Kind::Full {
            item.id = ac_render::FULL.into();
        }
        let own = ac_render::seq::films::place(&ctx.dir, &item.id);
        if item.id == ac_render::FULL {
            item.kind = ac_render::Kind::Full;
            follow(&ctx, &ctx.dir, &item).map_err(refuse)?;
        } else if !item.id.is_empty() && own.is_file() {
            follow(&ctx, &own, &item).map_err(refuse)?;
        }
        let old = list.items.iter().position(|i| i.id == item.id);
        // Made by hand, or changed for the first time: it is in work.
        let begun = old.is_none_or(|at| json!(list.items[at]) != json!(item));
        if begun && item.stage.is_none() && item.kind != ac_render::Kind::Full {
            item.stage = Some(ac_render::Stage::Work);
        }
        name(&list, &mut item, old.is_none());
        match old {
            Some(at) => {
                // Its exported files follow it to the folder of its new name or kind.
                let (was, now) = (
                    ac_render::out_dir(&ctx.dir, &list.items[at]),
                    ac_render::out_dir(&ctx.dir, &item),
                );
                if was != now && was.exists() && !now.exists() {
                    if let Some(parent) = now.parent() {
                        fs::create_dir_all(parent).map_err(refuse)?;
                    }
                    fs::rename(&was, &now).map_err(refuse)?;
                }
                list.items[at] = item;
            }
            None => list.items.push(item),
        }
    }
    list.schema_version = 1;
    list.session = ctx.session.name();
    fs::create_dir_all(ctx.dir.join("ai")).map_err(refuse)?;
    ac_post::write_json(&ctx.dir.join(VIDEOS), &list).map_err(refuse)?;
    videos(State(app)).await
}

#[derive(Deserialize)]
pub(super) struct ManyReq {
    ids: Vec<String>,
    /// Fields of an item, put over those each one has; null takes one away.
    #[serde(default)]
    set: serde_json::Map<String, Value>,
    /// The loudness of their sound (LUFS), or null for as recorded.
    #[serde(default, deserialize_with = "said")]
    loudness: Option<Option<f64>>,
}

/// Tells `null` from not there.
fn said<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Option<f64>>, D::Error> {
    Option::deserialize(d).map(Some)
}

/// What can be given to many videos at once.
const MANY: [&str; 8] = [
    "captions",
    "caption_skin",
    "caption_highlight",
    "caption_place",
    "caption_words",
    "vertical",
    "grade",
    "stage",
];

/// The same look, sound or stage for many videos: all of them or none, in one step.
pub(super) async fn set_many(State(app): State<Arc<App>>, Json(req): Json<ManyReq>) -> Api {
    app.edit_dir()?;
    if let Some(no) = req.set.keys().find(|k| !MANY.contains(&k.as_str())) {
        return Err(refuse(format!("{no} is each video's own")));
    }
    if (req.loudness.flatten()).is_some_and(|l| !(-40.0..=-5.0).contains(&l)) {
        return Err(refuse("loudness is -40 to -5 LUFS"));
    }
    let ctx = app.ctx().map_err(refuse)?;
    let mut list = load_videos(&ctx);
    for id in &req.ids {
        let item = (list.items.iter_mut()).find(|i| &i.id == id && i.id != ac_render::FULL);
        let item = item.ok_or_else(|| refuse(format!("There is no video {id}")))?;
        let mut now = json!(item);
        let fields = now.as_object_mut().expect("an item is an object");
        for (key, value) in &req.set {
            match value {
                Value::Null => drop(fields.remove(key)),
                // One frame keeps its place: only what is said of it changes.
                Value::Object(change) if key == "vertical" => {
                    let had = fields.entry("vertical").or_insert(json!({ "x": 0.5 }));
                    for (k, v) in change {
                        had[k] = v.clone();
                    }
                }
                _ => drop(fields.insert(key.clone(), value.clone())),
            }
        }
        let mut now: ac_render::Item = serde_json::from_value(now).map_err(refuse)?;
        if !req.set.contains_key("stage") && now.stage.is_none() {
            now.stage = Some(ac_render::Stage::Work);
        }
        *item = now;
    }
    if let Some(lufs) = req.loudness {
        // Which of them cannot have a timeline of its own is known before one is changed.
        let place = |id: &String| {
            ac_render::seq::films::start(&ctx, id).map_err(|e| {
                let of = list.items.iter().find(|i| &i.id == id);
                refuse(format!("{}: {e}", of.map_or(id.as_str(), |i| &i.title)))
            })
        };
        let places = (req.ids.iter().map(place)).collect::<std::result::Result<Vec<_>, _>>()?;
        for p in places {
            edit::set_loudness(&p, lufs).map_err(refuse)?;
        }
    }
    ac_post::write_json(&ctx.dir.join(VIDEOS), &list).map_err(refuse)?;
    videos(State(app)).await
}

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

/// The stretches of a video whose timeline says them (the full one, or one with its own): what
/// was cut from them, or put back, is an edit there, and so is another speed.
fn follow(ctx: &Ctx, place: &Path, item: &ac_render::Item) -> std::result::Result<(), String> {
    let spans = |it: &mut dyn Iterator<Item = [f64; 2]>| edit::merge(it.collect());
    let Some(plan) = ac_render::plan_at(ctx, place) else {
        return Ok(());
    };
    let all = [[0.0, edit::duration(ctx)?]];
    let was = edit::less(&all, &spans(&mut plan.iter().map(|s| [s.start, s.end])));
    let now = spans(&mut item.ranges.iter().map(|r| [r.start, r.end]));
    let now = edit::less(&all, &now);
    let (cut, back) = (edit::less(&now, &was), edit::less(&was, &now));
    if !cut.is_empty() {
        edit::push(place, "Cut in Shorts", cut, edit::Kind::Cut)?;
    }
    if !back.is_empty() {
        edit::push(place, "Put back in Shorts", back, edit::Kind::Restore)?;
    }
    let mut cuts = edit::load(place)?;
    let before = cuts.speeds.clone();
    for r in item.ranges.iter().filter(|r| !edit::waits(r.speed)) {
        let mid = (r.start + r.end) / 2.0;
        let plays = plan.iter().find(|s| mid >= s.start && mid < s.end);
        if plays.is_some_and(|s| (s.speed - r.speed).abs() > 1e-6) {
            cuts.speeds
                .retain(|p| p.to <= r.start + 0.01 || p.from >= r.end - 0.01);
            cuts.speeds.push(edit::Pace {
                from: r.start,
                to: r.end,
                speed: r.speed,
            });
        }
    }
    cuts.speeds.retain(|p| p.speed != 1.0);
    if cuts.speeds != before {
        edit::save(place, &cuts)?;
    }
    Ok(())
}

/// Gives a video its slug after its title, and its id when it is `new`.
pub(super) fn name(list: &ac_render::Suggestions, item: &mut ac_render::Item, new: bool) {
    if new {
        item.id = (1..)
            .map(|n| format!("{n:03}"))
            .find(|id| list.items.iter().all(|i| &i.id != id))
            .expect("an endless range");
    }
    let taken = |slug: &str| (list.items.iter()).any(|i| i.id != item.id && i.slug == slug);
    let slug = ac_core::series::slugify(&item.title);
    let mut base: String = slug.chars().take(50).collect();
    base = base.trim_matches('-').to_owned();
    if base.is_empty() {
        base = "video".into();
    }
    let numbered = |n: u32| match n {
        1 => base.clone(),
        _ => format!("{base}-{n}"),
    };
    let free = (1..).map(numbered).find(|slug| !taken(slug));
    item.slug = free.expect("an endless range");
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

/// The recording as a copy the page can jump about in.
pub(super) const PREVIEW: &str = "media/preview.mp4";

/// Whether a browser can seek in this file: an MP4 that is not fragmented. OBS writes
/// fragmented ones (they survive a crash), and a browser plays those only from the start.
pub(super) fn seekable(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let mp4 = matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("mp4" | "m4v" | "mov")
    );
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut at = 0u64;
    // The boxes at the top: sound and picture (`mdat`) before any fragment (`moof`).
    for _ in 0..16 {
        let mut head = [0u8; 16];
        if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut head).is_err() {
            break;
        }
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            1 => u64::from_be_bytes(head[8..16].try_into().expect("8 bytes")),
            n => u64::from(n),
        };
        match &head[4..8] {
            b"moof" => return false,
            b"mdat" => return mp4,
            _ if size < 8 => break,
            _ => at += size,
        }
    }
    mp4
}

/// The file the page shows the picture from: the recording, or its copy; none: the copy
/// has to be made first.
pub(super) fn picture(ctx: &Ctx) -> std::result::Result<Option<PathBuf>, String> {
    let master = ctx.shown_video()?;
    if seekable(&master) {
        return Ok(Some(master));
    }
    let copy = ctx.dir.join(PREVIEW);
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    Ok((copy.exists() && changed(&copy) >= changed(&master)).then_some(copy))
}

/// Makes the copy the page can jump about in. Nothing is encoded again.
// ponytail: a second file as large as the recording; a small encoded proxy if disk matters.
pub(super) async fn make_picture(State(app): State<Arc<App>>) -> Api {
    app.start("picture", |ctx| {
        if picture(ctx)?.is_some() {
            return Ok(());
        }
        let master = ctx.shown_video()?;
        let length = ctx.master()?.duration_s;
        let (part, copy) = (
            ctx.dir.join("media/preview.part.mp4"),
            ctx.dir.join(PREVIEW),
        );
        ctx.begin_task("picture", ctx.derived("logs/picture.log"));
        let args: Vec<std::ffi::OsString> = [
            "-i".into(),
            master.into_os_string(),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "0:a:0?".into(),
            "-c".into(),
            "copy".into(),
            "-movflags".into(),
            "+faststart".into(),
            part.clone().into_os_string(),
        ]
        .into();
        let made = tool::ffmpeg(ctx, args, length);
        ctx.end();
        made?;
        fs::rename(&part, &copy).map_err(|e| e.to_string())
    })
}

/// The recording's picture, to look at: 409 while its copy has yet to be made, 404 for a
/// recording without a picture.
pub(super) async fn video(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let Ok(ctx) = app.ctx() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !ctx.shown().is_ok_and(|m| m.width > 0) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match picture(&ctx) {
        Ok(Some(path)) => file(&path, &headers),
        Ok(None) => StatusCode::CONFLICT.into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// A small copy of the picture to look through fast: every few frames one that stands by
/// itself, so that a place in it shows at once while the playhead is dragged.
pub(super) const SCRUB: &str = "media/scrub.mp4";

/// The copies being made, and those that failed: not started twice.
pub(super) static SCRUBS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// `/media/scrub`: the copy; 409 while it is being made, which the asking starts.
pub(super) async fn scrub(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let Ok(ctx) = app.ctx() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // A made picture has a keyframe a second: it is its own copy to drag through.
    if ctx.master().is_ok_and(|m| m.width == 0) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let copy = ctx.dir.join(SCRUB);
    if copy.exists() {
        return file(&copy, &headers);
    }
    let Some(from) = ctx
        .shown()
        .ok()
        .filter(|m| m.width > 0)
        .and(ctx.shown_video().ok())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut making = SCRUBS.lock().unwrap_or_else(PoisonError::into_inner);
    if !making.contains(&copy) {
        making.push(copy.clone());
        // ponytail: outside the jobs, so that it does not hold them up for minutes; it has
        // no progress and no stop, and one that fails is not tried again until the editor
        // starts again. A job of its own if that is missed.
        std::thread::spawn(move || {
            let part = copy.with_extension("part.mp4");
            let made = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-i"])
                .arg(&from)
                .args(["-an", "-vf", "fps=15,scale=-2:360", "-c:v", "libx264"])
                .args([
                    "-preset",
                    "ultrafast",
                    "-tune",
                    "fastdecode",
                    "-g",
                    "3",
                    "-bf",
                    "0",
                ])
                .args([
                    "-crf",
                    "32",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                ])
                .arg(&part)
                .stdin(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if made && fs::rename(&part, &copy).is_ok() {
                SCRUBS
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .retain(|p| *p != copy);
            } else {
                let _ = fs::remove_file(&part);
            }
        });
    }
    StatusCode::CONFLICT.into_response()
}

/// What was exported of video `id` last, whatever it is.
pub(super) async fn last_out(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    let found = app.ctx().ok().and_then(|ctx| {
        let list = load_videos(&ctx);
        let item = list.items.iter().find(|i| i.id == id)?;
        ac_render::exported(&ac_render::out_dir(&ctx.dir, item), false)
    });
    match found {
        Some((_, path)) => file(&path, &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A file of the exported video `id`: the video, or its thumbnail.
pub(super) fn video_file(app: &App, id: &str, thumb: bool, headers: &HeaderMap) -> Response {
    let found = app.ctx().ok().and_then(|ctx| {
        let list = load_videos(&ctx);
        let dir = ac_render::out_dir(&ctx.dir, list.items.iter().find(|i| i.id == id)?);
        if thumb {
            Some(dir.join("thumb.jpg"))
        } else {
            rendered(&dir).map(|(_, file)| file)
        }
    });
    match found {
        Some(path) => file(&path, headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
pub(super) struct OutReq {
    /// "motion/<name>/<file>", or the id of a video: what was exported of it last.
    pub(super) what: String,
    /// "play" opens it in the computer's own player, "folder" shows where it is.
    pub(super) open: Option<String>,
}

/// An exported file: where it is and how large, opened when asked.
pub(super) async fn exported(State(app): State<Arc<App>>, Json(req): Json<OutReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let made = |id: &str| {
        let list = load_videos(&ctx);
        let item = list.items.iter().find(|i| i.id == id)?;
        ac_render::exported(&ac_render::out_dir(&ctx.dir, item), false)
    };
    let (meta, path) = match req.what.strip_prefix("motion/") {
        Some(at) => (None, motion::made(&app, at)),
        None => match made(&req.what) {
            Some((meta, path)) => (Some(meta), Some(path)),
            None => (None, None),
        },
    };
    let path = path.filter(|p| p.is_file());
    let path = path.ok_or_else(|| refuse("It is not exported yet"))?;
    match req.open.as_deref() {
        Some("play") => open::that_detached(&path).map_err(refuse)?,
        Some("folder") => {
            open::that_detached(path.parent().unwrap_or(&ctx.dir)).map_err(refuse)?;
        }
        _ => {}
    }
    // Of several files all of them.
    let size = |p: &Path| p.metadata().map_or(0, |m| m.len());
    let bytes = match path.parent().filter(|p| {
        p.starts_with(ctx.dir.join("out"))
            && p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("tracks"))
            || p.ends_with("pictures")
    }) {
        Some(dir) => fs::read_dir(dir).map_or(0, |d| d.flatten().map(|e| size(&e.path())).sum()),
        None => size(&path),
    };
    let encoder = meta.as_ref().map(|m| m.encoder.clone());
    let warnings = meta.map(|m| m.warnings);
    Ok(Json(
        json!({ "path": path, "bytes": bytes, "encoder": encoder, "warnings": warnings }),
    ))
}

pub(super) async fn video_out(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    video_file(&app, &id, false, &headers)
}

pub(super) async fn video_thumb(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    video_file(&app, &id, true, &headers)
}
