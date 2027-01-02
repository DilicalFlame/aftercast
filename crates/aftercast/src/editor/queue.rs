//! Making the exports of the list (`jobs`): one project after the other, several videos of it at
//! once, and sound alone beside them.

use super::*;
use crate::jobs::{self, Act, List, State as Stands};
use ac_render::export::{Ask, Plan};

#[derive(Deserialize)]
pub(super) struct VideosExportReq {
    /// Only these; none: every video that is new or changed.
    #[serde(default)]
    ids: Vec<String>,
    /// As what; else what YouTube takes.
    #[serde(default)]
    ask: Ask,
    /// And as these too.
    #[serde(default)]
    also: Vec<Ask>,
    /// These after them, each whole and as YouTube takes it.
    #[serde(default)]
    with: Vec<String>,
}

/// How many videos are encoded at once.
// ponytail: fixed; a setting if a card allows fewer sessions or the filters starve.
const AT_ONCE: usize = 3;

/// Puts the videos on the list, as `aftercast render` makes them. One that fails does not stop
/// the others.
pub(super) async fn export_videos(
    State(app): State<Arc<App>>,
    Json(req): Json<VideosExportReq>,
) -> Api {
    put(&app, req)?;
    // The page follows the job: it is there in a moment, or something else is before it.
    for _ in 0..40 {
        let begun = {
            let job = app.job();
            job.running && job.kind == "videos" && !job.batch.is_empty()
        };
        if begun || waits(&app).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(job(State(app)).await)
}

fn put(app: &Arc<App>, req: VideosExportReq) -> std::result::Result<(), (StatusCode, String)> {
    let ctx = app.ctx().map_err(refuse)?;
    let mut ids = req.ids;
    if ids.is_empty() {
        ids = load_videos(&ctx).items.into_iter().map(|i| i.id).collect();
    }
    let asks = [vec![req.ask], req.also].concat();
    // Two that would be one file are made once.
    let mut folders = std::collections::HashSet::new();
    let first = ids
        .iter()
        .flat_map(|id| asks.iter().map(move |a| (id, a.clone())))
        .filter(|(id, ask)| {
            let plan = Plan::new(&app.home, ask.clone(), Vec::new());
            let item = ac_render::checked(&ctx, id).map(|c| c.item);
            let (Ok(plan), Ok(item)) = (plan, item) else {
                return true; // said further on
            };
            folders.insert(plan.folder(&ac_render::out_dir(&ctx.dir, &item)))
        });
    let all = first.chain(req.with.iter().map(|id| (id, Ask::default())));
    let all = all.map(|(id, ask)| jobs::job(&app.home, &ctx.dir, id, ask));
    let all: Vec<jobs::Job> = all.collect::<std::result::Result<_, _>>().map_err(refuse)?;
    jobs::change(&app.home, |l| l.add_all(all)).map_err(refuse)?;
    wake(app);
    Ok(())
}

/// What an export of this project waits for, in words: none when none does, or it runs.
pub(super) fn waits(app: &App) -> Option<String> {
    let name = name_of(app)?;
    let list = jobs::read(&app.home);
    let mine = |j: &&jobs::Job| j.project == name;
    list.waiting().find(mine)?;
    {
        let job = app.job();
        if job.running {
            return (job.kind != "videos")
                .then(|| format!("{}. The export is next", busy(&job.kind)));
        }
    }
    if list.paused {
        return Some("The list of exports is paused".into());
    }
    let runs = |j: &&jobs::Job| j.state == Stands::Running && !mine(j);
    let other = list.jobs.iter().find(runs)?;
    Some(format!("It is next, after {}", other.title))
}

/// Takes the project's exports off the list again, before any began.
pub(super) fn stop_waiting(app: &App) {
    let Some(name) = name_of(app) else { return };
    let _ = jobs::change(&app.home, |l| {
        for j in l.jobs.iter_mut().filter(|j| j.project == name) {
            if j.state == Stands::Waiting {
                j.state = Stands::Stopped;
            }
        }
    });
}

fn name_of(app: &App) -> Option<String> {
    Some(app.dir().ok()?.file_name()?.to_string_lossy().into_owned())
}

/// The list, for the panel.
pub(super) async fn jobs(State(app): State<Arc<App>>) -> Api {
    let list = jobs::read(&app.home);
    let now = now();
    let mut out = json!(list);
    out["off_in"] = json!(list.off_at.map(|t| t.saturating_sub(now)));
    Ok(Json(out))
}

#[derive(Deserialize)]
pub(super) struct ChangeReq {
    /// Which one; 0: the whole list.
    #[serde(default)]
    id: u64,
    act: Option<Act>,
    /// Shows where its file is.
    #[serde(default)]
    open: bool,
}

pub(super) async fn change_jobs(State(app): State<Arc<App>>, Json(req): Json<ChangeReq>) -> Api {
    if req.open {
        let list = jobs::read(&app.home);
        let file = list
            .jobs
            .into_iter()
            .find(|j| j.id == req.id)
            .and_then(|j| j.file);
        let file = file.filter(|f| f.exists());
        let file = file.ok_or_else(|| refuse("The file is not there any more"))?;
        open::that_detached(file.parent().unwrap_or(&file)).map_err(refuse)?;
    }
    if let Some(act) = req.act {
        let done = jobs::change(&app.home, |l| l.act(req.id, act));
        done.and_then(|d| d).map_err(refuse)?;
        wake(&app);
    }
    jobs(State(app)).await
}

/// The kinds of file several projects can be exported as.
pub(super) async fn kinds(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({ "presets": ac_render::export::presets(&app.home) }))
}

#[derive(Deserialize)]
pub(super) struct AddReq {
    /// The whole videos of these projects.
    projects: Vec<String>,
    asks: Vec<Ask>,
}

pub(super) async fn add_jobs(State(app): State<Arc<App>>, Json(req): Json<AddReq>) -> Api {
    let mut all = Vec::new();
    for name in &req.projects {
        let dir = find_project(&app.home, &app.config_path, name)?;
        for ask in &req.asks {
            all.push(jobs::job(&app.home, &dir, ac_render::FULL, ask.clone()).map_err(refuse)?);
        }
    }
    jobs::change(&app.home, |l| l.add_all(all)).map_err(refuse)?;
    wake(&app);
    jobs(State(app)).await
}

/// Makes what waits, where no program does so yet.
pub(super) fn wake(app: &Arc<App>) {
    let list = jobs::read(&app.home);
    for light in [false, true] {
        let due = |j: &jobs::Job| {
            j.light == light && matches!(j.state, Stands::Waiting | Stands::Running)
        };
        if list.jobs.iter().any(due) {
            let app = Arc::clone(app);
            std::thread::spawn(move || lane(&app, light));
        }
    }
}

/// `aftercast jobs run`: makes all of them here, and comes back when they are made; `tell`
/// hears the list as it goes on.
pub(crate) fn run_all(home: &Home, config_path: &Path, mut tell: impl FnMut(&List)) {
    let app = App::new(home, config_path, None, Claude::default(), Open::default());
    loop {
        wake(&app);
        std::thread::sleep(std::time::Duration::from_secs(1));
        let list = jobs::read(home);
        tell(&list);
        let goes_on = |j: &jobs::Job| matches!(j.state, Stands::Waiting | Stands::Running);
        if list.paused || !list.jobs.iter().any(goes_on) {
            return;
        }
    }
}

/// One lane of the list, pictures or sound alone, until nothing waits in it.
fn lane(app: &Arc<App>, light: bool) {
    let name = if light { "sound" } else { "picture" };
    let file = app.home.join("state").join(format!("exports-{name}.lock"));
    let Ok(one) = fs::File::create(file) else {
        return;
    };
    if one.try_lock().is_err() {
        return; // this program, or another one, is at it
    }
    // Nobody makes what stands as being made: the program was closed.
    let _ = jobs::change(&app.home, |l| l.recover(light));
    loop {
        let list = jobs::read(&app.home);
        if list.paused {
            return;
        }
        let mut busy = false;
        let next = list.waiting().filter(|j| j.light == light).find_map(|j| {
            let shelf = (&app.home, app.config_path.as_path(), &app.claude, &app.open);
            match App::of(shelf, &j.project) {
                Ok(app) if app.job().running => {
                    busy = true;
                    None
                }
                got => Some((j.id, got)),
            }
        });
        match next {
            Some((_, Ok(project))) => {
                let worker = Arc::clone(&project);
                if project
                    .start("videos", move |_| export_batch(&worker, light))
                    .is_ok()
                {
                    while project.job().running {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
            Some((id, Err((_, why)))) => {
                let _ = jobs::change(&app.home, |l| {
                    for j in l.jobs.iter_mut().filter(|j| j.id == id) {
                        (j.state, j.error) = (Stands::Failed, Some(why.clone()));
                    }
                });
            }
            None if busy => std::thread::sleep(std::time::Duration::from_secs(1)),
            None => break,
        }
    }
    drop(one);
    power_off_after(&app.home);
}

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// Seconds the owner has to say no before the computer is switched off.
const WARNED: u64 = 60;

/// When the last job ended and the owner asked for it, switches the computer off, a minute later.
fn power_off_after(home: &Home) {
    let due = jobs::change(home, |l| {
        let done = l.then_off && !l.jobs.iter().any(|j| j.state.open());
        done.then(|| {
            l.then_off = false;
            l.off_at = Some(now() + WARNED);
            l.off_at
        })
    });
    let Ok(Some(at)) = due else { return };
    std::thread::sleep(std::time::Duration::from_secs(WARNED));
    if jobs::read(home).off_at != at {
        return; // it was taken back, or something more was asked for
    }
    let _ = jobs::change(home, |l| l.off_at = None);
    // Never while it is being worked on: a test that asks for it would do it.
    if cfg!(debug_assertions) {
        println!("the computer would be switched off now");
        return;
    }
    let off = std::process::Command::new("shutdown")
        .args(["/s", "/t", "0"])
        .status();
    if let Err(e) = off {
        tracing::warn!("the computer could not be switched off: {e}");
    }
}

/// What a video is encoded from: what the timeline's clips play, and the made video where it
/// had to be made again. Shared by the videos made together, the last one removes its files.
type Made = Arc<HashMap<String, ac_render::Made>>;

/// The batch and the list tell each other: how far each is, which of them the owner stopped, and
/// what else of this project comes next. Without an answer from the list, it goes on as it is.
fn sync(app: &App, light: bool) {
    let Some(name) = name_of(app) else { return };
    let mut job = app.job();
    let all = app.stop.load(Ordering::Relaxed);
    let _ = jobs::change(&app.home, |l| {
        for e in &mut job.batch {
            let Some(j) = l.jobs.iter_mut().find(|j| j.id == e.n) else {
                e.stop.store(true, Ordering::Relaxed);
                continue;
            };
            if e.open() && (all || matches!(j.state, Stands::Stopped | Stands::Paused)) {
                e.stop.store(true, Ordering::Relaxed);
                if e.state == "waiting" {
                    e.state = "stopped";
                }
            }
            if matches!(j.state, Stands::Stopped | Stands::Paused) {
                continue;
            }
            j.fraction = e.fraction;
            j.state = match e.state {
                "waiting" => Stands::Waiting,
                "done" => Stands::Done,
                "failed" => Stands::Failed,
                "stopped" => Stands::Stopped,
                _ => Stands::Running,
            };
            j.error.clone_from(&e.error);
            j.file.clone_from(&e.file);
        }
        if l.paused || all {
            return;
        }
        for j in l.waiting() {
            if job.batch.iter().any(|e| e.n == j.id) {
                continue;
            }
            match j.project == name && (j.light || !light) {
                true => job.batch.push(Entry::new(j)),
                false if j.light != light => {}
                false => break, // another project's turn
            }
        }
    });
}

/// What the pictures of a video are made by: those alike are made once.
fn alike(app: &App, ask: &Ask) -> (Option<[u64; 2]>, bool, Option<u64>) {
    let plan = Plan::new(&app.home, ask.clone(), Vec::new()).ok();
    let part = ask
        .from
        .map(|a| [a, ask.to.unwrap_or(0.0)].map(f64::to_bits));
    let fps = plan.and_then(|p| p.preset.fps);
    (part, ask.frame, fps.map(f64::to_bits))
}

/// Takes the project's videos as they come. The pictures of all those waiting are made in one
/// go ([`prepare_videos`]), then they are encoded [`AT_ONCE`] at a time, while the pictures
/// of any asked for since are made.
fn export_batch(app: &Arc<App>, light: bool) -> std::result::Result<(), String> {
    let ready: Mutex<VecDeque<(u64, Made)>> = Mutex::default();
    sync(app, light);
    let mut told = std::time::Instant::now();
    std::thread::scope(|scope| {
        let mut preparing: Option<std::thread::ScopedJoinHandle<'_, ()>> = None;
        loop {
            if told.elapsed().as_millis() > 700 {
                sync(app, light);
                told = std::time::Instant::now();
            }
            if preparing.as_ref().is_some_and(|t| t.is_finished()) {
                preparing = None;
            }
            let mut queue = ready.lock().unwrap_or_else(PoisonError::into_inner);
            let mut job = app.job();
            queue.retain(|(n, _)| {
                let e = job.batch.iter_mut().find(|e| e.n == *n);
                let off = e.filter(|e| e.stop.load(Ordering::Relaxed));
                off.map(|e| e.state = "stopped").is_none()
            });
            // Those made alike go together.
            let waits = |e: &&Entry| e.state == "waiting";
            let waiting: Vec<(u64, String, Ask)> = match job.batch.iter().find(waits) {
                Some(first) if preparing.is_none() => {
                    let key = alike(app, &first.ask);
                    let all = job.batch.iter().filter(waits);
                    let all = all.filter(|e| alike(app, &e.ask) == key);
                    all.map(|e| (e.n, e.id.clone(), e.ask.clone())).collect()
                }
                _ => Vec::new(),
            };
            if !waiting.is_empty() {
                for e in &mut job.batch {
                    if waiting.iter().any(|w| w.0 == e.n) {
                        e.state = "preparing";
                    }
                }
                let ready = &ready;
                preparing = Some(scope.spawn(move || {
                    let run = std::panic::AssertUnwindSafe(|| prepare_videos(app, &waiting));
                    let made = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                        Err("it crashed: see the log in the project's derived/logs".into())
                    });
                    match made {
                        Ok(made) => ready
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend(waiting.into_iter().map(|w| (w.0, Arc::clone(&made)))),
                        Err(why) => {
                            for w in waiting {
                                ended(app, w.0, Err(why.clone()));
                            }
                        }
                    }
                }));
            }
            let making = job.batch.iter().filter(|e| e.state == "making").count();
            if making < AT_ONCE
                && let Some((n, made)) = queue.pop_front()
            {
                if let Some(e) = job.batch.iter_mut().find(|e| e.n == n) {
                    e.state = "making";
                }
                scope.spawn(move || {
                    let run = std::panic::AssertUnwindSafe(|| export_one(app, n, &made));
                    let done = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                        Err("it crashed: see the log in the video's folder".into())
                    });
                    for slices in Arc::into_inner(made).into_iter().flatten() {
                        if let Some(slices) = slices.1.slices {
                            slices.remove();
                        }
                    }
                    ended(app, n, done);
                });
            } else if preparing.is_none() && !job.batch.iter().any(Entry::open) {
                break;
            }
            drop((job, queue));
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    sync(app, light);
    let job = app.job();
    let failed: Vec<String> = job.batch.iter().filter_map(|e| e.error.clone()).collect();
    if app.stop.load(Ordering::Relaxed) {
        Err(tool::STOPPED.into())
    } else if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n"))
    }
}

/// Changes the batch's entry `n`; the job's one bar is how far the whole batch is.
fn entry(app: &App, n: u64, change: impl FnOnce(&mut Entry)) {
    let mut job = app.job();
    if let Some(e) = job.batch.iter_mut().find(|e| e.n == n) {
        change(e);
    }
    let sum: f64 = job.batch.iter().map(|e| e.fraction).sum();
    job.fraction = sum / job.batch.len().max(1) as f64;
}

fn ended(app: &App, n: u64, done: std::result::Result<PathBuf, String>) {
    let all = app.stop.load(Ordering::Relaxed);
    entry(app, n, |e| {
        let stopped = all || e.stop.load(Ordering::Relaxed);
        e.state = match &done {
            Ok(_) => "done",
            Err(_) if stopped => "stopped",
            Err(_) => "failed",
        };
        match done {
            Ok(file) => (e.fraction, e.file) = (1.0, Some(file)),
            Err(why) if !stopped => e.error = Some(why),
            Err(_) => {}
        }
    });
}

/// How much of a video's bar is its pictures, when they have to be made; the rest is its
/// encode.
const PICTURES: f64 = 0.5;

/// A made video that is small, or from before the timeline changed, is made again where
/// the videos `all` cut from it, and nowhere else.
fn prepare_videos(app: &Arc<App>, all: &[(u64, String, Ask)]) -> std::result::Result<Made, String> {
    let mut ctx = app.ctx()?;
    ctx.stop = Some(Arc::clone(&app.stop));
    let (tell, mine) = (Arc::clone(app), all.iter().map(|w| w.0).collect::<Vec<_>>());
    ctx.on_progress = Some(Box::new(move |_, fraction| {
        for n in &mine {
            entry(&tell, *n, |e| {
                e.fraction = e.fraction.max(fraction * PICTURES)
            });
        }
    }));
    let plan = |w: &(u64, String, Ask)| crate::export::plan(&app.home, &ctx, &w.1, w.2.clone());
    let plans: Vec<Plan> = all
        .iter()
        .map(plan)
        .collect::<std::result::Result<_, _>>()?;
    // One with a picture, if any has: sound alone asks for none.
    let plan = plans.iter().find(|p| !p.sound_only()).unwrap_or(&plans[0]);
    plan.asked(&mut ctx);
    let mut ids: Vec<String> = all.iter().map(|w| w.1.clone()).collect();
    ids.dedup();
    crate::board_cmd::made_for(&app.home, &mut ctx, &ids, Some(plan)).map(Arc::new)
}

fn export_one(app: &Arc<App>, n: u64, made: &Made) -> std::result::Result<PathBuf, String> {
    let e = app.job().batch.iter().find(|e| e.n == n).cloned();
    let Entry { id, ask, stop, .. } = e.ok_or("it is gone from the list")?;
    let mut ctx = app.ctx()?;
    ctx.stop = Some(stop);
    let tell = Arc::clone(app);
    let sliced = made.values().any(|m| m.slices.is_some());
    let from = if sliced { PICTURES } else { 0.0 };
    ctx.on_progress = Some(Box::new(move |_, fraction| {
        let at = from + (1.0 - from) * fraction;
        entry(&tell, n, |e| e.fraction = e.fraction.max(at));
    }));
    let plan = crate::export::plan(&app.home, &ctx, &id, ask)?;
    plan.asked(&mut ctx);
    let opts = ac_render::Options {
        ids: vec![id.clone()],
        dry_run: false,
        force: false,
        // As the page's preview shows them: on the picture. (`aftercast render` goes by
        // `render.keys_overlay` and `render.captions`.)
        keys: config::KeysOverlay::Burn,
        captions: config::Captions::Burn,
        made: made.as_ref().clone(),
        export: Some(plan.clone()),
    };
    let mut out = None;
    for (c, outcome) in ac_render::run(&mut ctx, &opts)? {
        if let ac_render::Outcome::Failed(why) = outcome {
            return Err(format!("{}: {why}", c.item.title));
        }
        let dir = plan.folder(&ac_render::out_dir(&ctx.dir, &c.item));
        out = ac_render::exported_in(&dir).map(|x| x.1);
    }
    out.ok_or_else(|| format!("There is no video {id}"))
}
