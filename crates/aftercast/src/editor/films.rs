//! The timelines of a project: which one a request is about, and the list of them.

use super::*;
use ac_render::seq::films;

tokio::task_local! {
    /// The video a request is about: the page of a project is told apart by its address,
    /// `/p/<project>/t/<video>/...`, so that two tabs may each have another one open.
    pub(super) static FILM: Option<String>;
}
std::thread_local! {
    /// The same for the thread of a job, as it was when the job was asked for.
    static JOBS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The video this is about; none: the project's own timeline.
pub(super) fn film() -> Option<String> {
    let id = FILM
        .try_with(Clone::clone)
        .unwrap_or_else(|_| JOBS.with(|j| j.borrow().clone()));
    id.filter(|id| id != ac_render::FULL)
}

/// On the thread of a job: what it is about.
pub(super) fn job_is_about(film: Option<String>) {
    JOBS.with(|j| *j.borrow_mut() = film);
}

/// `t/<video>/<rest>` of an address, parted.
pub(super) fn parted(path: &str) -> (Option<String>, &str) {
    let of = path.strip_prefix("t/").and_then(|p| p.split_once('/'));
    match of {
        Some((id, rest)) if plain(id) => (Some(id.to_owned()), rest),
        _ => (None, path),
    }
}

/// An id as the videos have them: nothing that walks elsewhere.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.len() <= 8 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

impl App {
    /// The open timeline to look at: the project's while the video has none of its own.
    pub(super) fn place(&self) -> std::result::Result<PathBuf, String> {
        let dir = self.dir()?;
        let own = film().map(|id| films::place(&dir, &id));
        Ok(own.filter(|p| p.is_file()).unwrap_or(dir))
    }

    /// The open timeline to change: a video gets its own with the first change to it. Refused
    /// while the assistant is at work.
    pub(super) fn edit_place(&self) -> std::result::Result<PathBuf, (StatusCode, String)> {
        let dir = self.edit_dir()?;
        match film() {
            Some(id) => films::start(&self.ctx().map_err(refuse)?, &id).map_err(refuse),
            None => Ok(dir),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct FilmReq {
    /// A new one with this title, empty of cuts; with `of` a copy of that video, or of the
    /// whole one (`full`).
    #[serde(default)]
    new: Option<String>,
    #[serde(default)]
    of: Option<String>,
    #[serde(default)]
    upright: bool,
}

/// One more timeline. What it is called, where it is exported and how it is taken away is the
/// list of videos' (`/api/videos`).
pub(super) async fn add_film(State(app): State<Arc<App>>, Json(req): Json<FilmReq>) -> Api {
    app.edit_dir()?;
    let before = app.before();
    let id = tokio::task::block_in_place(|| {
        let ctx = app.ctx()?;
        add(&ctx, req.new.as_deref(), req.of.as_deref(), req.upright)
    })
    .map_err(refuse)?;
    if let Some(b) = before {
        app.changed_as(b, Some("Made a timeline".into()));
    }
    let Json(mut all) = videos(State(app)).await?;
    all["made"] = json!(id);
    Ok(Json(all))
}

/// Makes a timeline named `title`, all of the recording or a copy of video `of`: its id.
pub(crate) fn add(
    ctx: &Ctx,
    title: Option<&str>,
    of: Option<&str>,
    upright: bool,
) -> std::result::Result<String, String> {
    let mut list = load_videos(ctx);
    let source = of.unwrap_or(ac_render::FULL);
    let from = list.items.iter().find(|i| i.id == source);
    let from = from.ok_or_else(|| format!("There is no video {source}"))?;
    let mut item = from.clone();
    item.title = match title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.chars().take(100).collect(),
        None => format!("{} copy", from.title.chars().take(90).collect::<String>()),
    };
    if item.kind == ac_render::Kind::Full || of.is_none() {
        item.kind = ac_render::Kind::Clip;
    }
    if of.is_none() {
        item.vertical = upright.then(|| ac_render::Vertical {
            x: 0.5,
            ..Default::default()
        });
        item.ranges.clear();
    }
    name(&list, &mut item, true);
    let to = films::place(&ctx.dir, &item.id);
    // All it is made of: the other's own timeline, the project's with its cuts, or nothing yet.
    let old = films::place(&ctx.dir, source);
    let mut seq = match of {
        None => ac_render::seq::Sequence::default(),
        Some(ac_render::FULL) => ac_render::seq::load(&ctx.dir)?,
        Some(_) if old.is_file() => ac_render::seq::load(&old)?,
        // One without its own is copied as it is, and starts one when it is changed.
        Some(_) => {
            list.items.push(item.clone());
            keep(ctx, &list)?;
            return Ok(item.id);
        }
    };
    if seq.cut.is_none() {
        let cuts = match of {
            None => edit::Cuts {
                schema_version: 1,
                ..Default::default()
            },
            _ => edit::load(&ctx.dir)?,
        };
        seq.cut = Some(cuts);
    }
    seq.marked = true;
    if upright {
        seq.size = [ac_render::UPRIGHT.0, ac_render::UPRIGHT.1];
    }
    fs::create_dir_all(to.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    ac_post::write_json(&to, &seq)?;
    let id = item.id.clone();
    list.items.push(item);
    keep(ctx, &list)?;
    Ok(id)
}

fn keep(ctx: &Ctx, list: &ac_render::Suggestions) -> std::result::Result<(), String> {
    fs::create_dir_all(ctx.dir.join("ai")).map_err(|e| e.to_string())?;
    ac_post::write_json(&ctx.dir.join(VIDEOS), list)
}

/// `aftercast clip timelines`.
pub(crate) fn timelines(
    ctx: &Ctx,
    action: Option<crate::cli::TimelineAction>,
) -> std::result::Result<(), String> {
    use crate::cli::TimelineAction as T;
    let find = |list: &ac_render::Suggestions, id: &str| {
        let at = list.items.iter().position(|i| i.id == id);
        at.ok_or_else(|| format!("There is no timeline {id}"))
    };
    match action {
        None => {}
        Some(T::New { title, upright }) => drop(add(ctx, Some(&title), None, upright)?),
        Some(T::Copy { id, title }) => drop(add(ctx, title.as_deref(), Some(&id), false)?),
        Some(T::Rename { id, title }) => {
            let mut list = load_videos(ctx);
            let at = find(&list, &id)?;
            let mut item = list.items[at].clone();
            item.title = title.trim().to_owned();
            if item.title.is_empty() {
                return Err("It needs a title".into());
            }
            name(&list, &mut item, false);
            list.items[at] = item;
            keep(ctx, &list)?;
        }
        Some(T::Remove { id }) => {
            if id == ac_render::FULL {
                return Err("The full video is the project itself".into());
            }
            let mut list = load_videos(ctx);
            let at = find(&list, &id)?;
            list.items.remove(at);
            trash(&ctx.dir, &id).map_err(|e| e.to_string())?;
            keep(ctx, &list)?;
        }
    }
    let own = films::ids(&ctx.dir);
    for i in load_videos(ctx).items {
        let length = edit::length(
            &(i.ranges.iter())
                .map(|r| edit::Seg {
                    start: r.start,
                    end: r.end,
                    speed: r.speed,
                })
                .collect::<Vec<_>>(),
        );
        let note = match own.contains(&i.id) {
            true => "",
            false if i.kind == ac_render::Kind::Full => "",
            false => "  (as the whole video has it)",
        };
        let kind = i.kind.name();
        println!(
            "{:<5} {kind:<11} {:>8}  {}{note}",
            i.id,
            edit::clock(length),
            i.title
        );
    }
    Ok(())
}

/// Takes the timeline of video `id` away, to `.trash/`.
pub(crate) fn trash(dir: &Path, id: &str) -> std::io::Result<()> {
    let own = films::place(dir, id);
    if !own.is_file() {
        return Ok(());
    }
    let to = dir.join(".trash/timelines");
    fs::create_dir_all(&to)?;
    fs::rename(own, to.join(format!("{id}.json")))
}
