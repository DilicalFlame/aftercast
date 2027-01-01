//! What is cut and what plays: cuts, marks, loudness, pauses, undo, the lines and their
//! spelling.

use super::*;

#[derive(Deserialize)]
pub(super) struct CutReq {
    /// Source seconds.
    #[serde(default)]
    pub(super) ranges: Vec<[f64; 2]>,
    /// Chunk runs, first and last, from 1: each with the pause after it.
    #[serde(default)]
    pub(super) chunks: Vec<[usize; 2]>,
    pub(super) why: String,
    #[serde(default)]
    pub(super) kind: edit::Kind,
}

pub(super) async fn cut(State(app): State<Arc<App>>, Json(req): Json<CutReq>) -> Api {
    app.edit_dir()?;
    let ctx = app.ctx().map_err(refuse)?;
    let duration = edit::duration(&ctx).map_err(refuse)?;
    let mut ranges = req.ranges;
    if !req.chunks.is_empty() {
        let lines: edit::Chunks =
            ac_post::read_json(&ctx.derived("chunks.json")).map_err(refuse)?;
        for [first, last] in req.chunks {
            if first == 0 || first > last || last > lines.chunks.len() {
                return Err(refuse(format!("no lines {first} to {last}")));
            }
            ranges.push(edit::chunk_span(&lines.chunks, first, last, duration));
        }
    }
    if ranges.is_empty()
        || ranges
            .iter()
            .any(|r| !(r[0] >= 0.0 && r[0] < r[1] && r[1] <= duration + 0.5))
    {
        return Err(refuse("nothing to cut, or a range outside the recording"));
    }
    if let Some(open) = app.scoped(&ctx) {
        let ranges = edit::merge(ranges);
        let mut list = load_videos(&ctx);
        let item = list.items.iter_mut().find(|i| i.id == open.id);
        let item = item.ok_or_else(|| refuse("the video is gone"))?;
        item.ranges = match req.kind {
            edit::Kind::Cut => cut_from(&item.ranges, &ranges),
            edit::Kind::Restore => put_back(&item.ranges, &ranges),
            edit::Kind::Mute => return Err(refuse("silencing is for the full video")),
        };
        if item.ranges.is_empty() {
            return Err(refuse("that would leave nothing of the video"));
        }
        ac_post::write_json(&ctx.dir.join(VIDEOS), &list).map_err(refuse)?;
        return project(State(app)).await;
    }
    edit::push(&ctx.dir, req.why.trim(), ranges, req.kind).map_err(refuse)?;
    project(State(app)).await
}

#[derive(Deserialize)]
pub(super) struct CutToReq {
    /// Seconds of the recording.
    at: f64,
    /// The part before it goes, from the start of the line; else the part after it.
    start: bool,
    /// No word is cut in half.
    #[serde(default)]
    words: bool,
}

/// What a line says before or after the playhead, cut: with no clip in hand, the trims to
/// the playhead are for the voice.
pub(super) async fn cut_to(state: State<Arc<App>>, Json(req): Json<CutToReq>) -> Api {
    let ctx = state.0.ctx().map_err(refuse)?;
    let lines: edit::Chunks = ac_post::read_json(&ctx.derived("chunks.json")).map_err(refuse)?;
    let range = edit::beside(&lines.chunks, req.at, req.start, req.words).map_err(refuse)?;
    let cut_ = CutReq {
        ranges: vec![range],
        chunks: Vec::new(),
        why: "trimmed to the playhead".into(),
        kind: edit::Kind::Cut,
    };
    cut(state, Json(cut_)).await
}

/// The stretches of a video less `gone` (sorted and merged). An edge a cut makes is taken as
/// it is; a piece too short to be a stretch goes with the cut.
pub(super) fn cut_from(ranges: &[ac_render::Range], gone: &[[f64; 2]]) -> Vec<ac_render::Range> {
    let mut out = Vec::new();
    for r in ranges {
        for [a, b] in edit::less(&[[r.start, r.end]], gone) {
            if b - a < 0.05 {
                continue;
            }
            out.push(ac_render::Range {
                start: a,
                end: b,
                exact_start: a != r.start || r.exact_start,
                exact_end: b != r.end || r.exact_end,
                ..r.clone()
            });
        }
    }
    out
}

/// The stretches of a video with `back` (sorted and merged) in them again: the stretches it
/// touches grow over it and become one, and where it touches none it is a stretch of its
/// own, where it falls in time.
pub(super) fn put_back(ranges: &[ac_render::Range], back: &[[f64; 2]]) -> Vec<ac_render::Range> {
    let mut out = ranges.to_vec();
    for &[a, b] in back {
        let near = |r: &ac_render::Range| r.end >= a - 0.011 && r.start <= b + 0.011;
        let Some(at) = out.iter().position(near) else {
            let at = out.iter().position(|r| r.start > a).unwrap_or(out.len());
            out.insert(
                at,
                ac_render::Range {
                    start: a,
                    end: b,
                    speed: 1.0,
                    session: None,
                    label: None,
                    layers: Vec::new(),
                    with: Vec::new(),
                    exact_start: true,
                    exact_end: true,
                },
            );
            continue;
        };
        let mut one = out[at].clone();
        for r in out.iter().filter(|r| near(r)) {
            if r.start < one.start {
                (one.start, one.exact_start) = (r.start, r.exact_start);
            }
            if r.end > one.end {
                (one.end, one.exact_end) = (r.end, r.exact_end);
            }
        }
        if a < one.start {
            (one.start, one.exact_start) = (a, true);
        }
        if b > one.end {
            (one.end, one.exact_end) = (b, true);
        }
        out.retain(|r| !near(r));
        out.insert(at.min(out.len()), one);
    }
    out
}

#[derive(Deserialize)]
pub(super) struct ScopeReq {
    pub(super) id: Option<String>,
}

/// The video open in the page: from here on the edit is that video's.
pub(super) async fn set_scope(State(app): State<Arc<App>>, Json(req): Json<ScopeReq>) -> Api {
    *app.scope.lock().unwrap_or_else(PoisonError::into_inner) = req.id;
    project(State(app)).await
}

/// A place the owner marked while listening, with a note: `.trash/marks.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Mark {
    /// Source seconds.
    pub(super) at: f64,
    #[serde(default)]
    pub(super) note: String,
}

pub(super) const MARKS: &str = ".trash/marks.json";

pub(super) fn marks(dir: &Path) -> Vec<Mark> {
    ac_post::read_json(&dir.join(MARKS)).unwrap_or_default()
}

#[derive(Deserialize)]
pub(super) struct MarkReq {
    pub(super) at: f64,
    pub(super) note: Option<String>,
    #[serde(default)]
    pub(super) remove: bool,
}

/// Adds the mark at `at`, changes its note, or removes it.
pub(super) async fn mark(State(app): State<Arc<App>>, Json(req): Json<MarkReq>) -> Api {
    if !(req.at.is_finite() && req.at >= 0.0) {
        return Err(refuse("a mark is at a second of the recording"));
    }
    let dir = app.dir().map_err(refuse)?;
    let mut all = marks(&dir);
    let old = all.iter().position(|m| (m.at - req.at).abs() < 0.005);
    let note = req.note.unwrap_or_default().trim().to_owned();
    match (old, req.remove) {
        (Some(i), true) => drop(all.remove(i)),
        (Some(i), false) => all[i].note = note,
        (None, false) => all.push(Mark { at: req.at, note }),
        (None, true) => {}
    }
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    fs::create_dir_all(dir.join(".trash")).map_err(refuse)?;
    ac_post::write_json(&dir.join(MARKS), &all).map_err(refuse)?;
    project(State(app)).await
}

#[derive(Deserialize)]
pub(super) struct LoudReq {
    /// LUFS; none leaves the level as recorded.
    pub(super) lufs: Option<f64>,
}

pub(super) async fn loudness(State(app): State<Arc<App>>, Json(req): Json<LoudReq>) -> Api {
    if req.lufs.is_some_and(|l| !(-40.0..=-5.0).contains(&l)) {
        return Err(refuse("loudness is -40 to -5 LUFS"));
    }
    edit::set_loudness(&app.edit_dir()?, req.lufs).map_err(refuse)?;
    let lufs = req.lufs.map(config::Value::Float);
    keep_for_series(&app, vec![("loudness", lufs)])?;
    project(State(app)).await
}

#[derive(Deserialize)]
pub(super) struct UndoReq {
    pub(super) id: Option<u32>,
    /// Several at once (a turn of the assistant): those no longer there are passed over.
    #[serde(default)]
    pub(super) ids: Vec<u32>,
}

pub(super) async fn undo(State(app): State<Arc<App>>, Json(req): Json<UndoReq>) -> Api {
    let dir = app.edit_dir()?;
    if req.ids.is_empty() {
        edit::pop(&dir, req.id).map_err(refuse)?;
    }
    for id in req.ids {
        let _ = edit::pop(&dir, Some(id));
    }
    project(State(app)).await
}

#[derive(Deserialize)]
pub(super) struct PauseReq {
    /// Longest pause kept; none leaves pauses as recorded.
    pub(super) max_s: Option<f64>,
    /// What lies beyond plays this many times faster; none drops it.
    pub(super) speed: Option<f64>,
    /// With `/api/pause`: the one pause this is for, and `clear` to give it the rule of
    /// the rest again.
    pub(super) gap: Option<[f64; 2]>,
    #[serde(default)]
    pub(super) clear: bool,
}

impl PauseReq {
    pub(super) fn checked(self) -> std::result::Result<Self, (StatusCode, String)> {
        let fine = self.max_s.is_none_or(|m| m.is_finite() && m >= 0.0)
            && self.speed.is_none_or(|s| (1.0..=16.0).contains(&s));
        if fine {
            Ok(self)
        } else {
            Err(refuse("a pause is 0 s or more, a speed 1 to 16"))
        }
    }
}

pub(super) async fn pauses(State(app): State<Arc<App>>, Json(req): Json<PauseReq>) -> Api {
    let req = req.checked()?;
    let speed = req.speed.filter(|s| *s > 1.0);
    edit::set_pauses(&app.edit_dir()?, req.max_s, speed).map_err(refuse)?;
    let rule = vec![
        ("pause_max_s", req.max_s.map(config::Value::Float)),
        ("pause_speed", speed.map(config::Value::Float)),
    ];
    keep_for_series(&app, rule)?;
    project(State(app)).await
}

pub(super) async fn pause(State(app): State<Arc<App>>, Json(req): Json<PauseReq>) -> Api {
    let req = req.checked()?;
    let gap = req.gap.ok_or_else(|| refuse("which pause?"))?;
    let rule = (!req.clear).then(|| edit::PauseRule {
        at: (gap[0] + gap[1]) / 2.0,
        max_s: req.max_s,
        speed: req.speed.filter(|s| *s > 1.0),
    });
    edit::set_pause_rule(&app.edit_dir()?, gap, rule).map_err(refuse)?;
    project(State(app)).await
}

/// The job, and the assistant's work beside it.
pub(super) async fn job(State(app): State<Arc<App>>) -> Json<Value> {
    let mut job = json!(*app.job());
    job["claude"] = json!(*app.asked());
    Json(job)
}

#[derive(Deserialize)]
pub(super) struct SplitReq {
    pub(super) chunk: usize,
}

/// The lines as they were before the last job that changed them.
pub(super) const LINES_BEFORE: &str = ".trash/lines.before.json";

/// Runs `work`, and if it changed the lines keeps the old ones for `/api/lines/undo`.
pub(super) fn keeping_lines(
    ctx: &mut Ctx,
    work: impl FnOnce(&mut Ctx) -> std::result::Result<(), String>,
) -> std::result::Result<(), String> {
    let lines = ctx.derived("chunks.json");
    let old = fs::read(&lines).ok();
    let result = work(ctx);
    if let Some(old) = old
        && fs::read(&lines).ok().as_ref() != Some(&old)
    {
        let keep = ctx.dir.join(LINES_BEFORE);
        fs::create_dir_all(ctx.dir.join(".trash")).map_err(|e| e.to_string())?;
        fs::write(&keep, old).map_err(|e| format!("{}: {e}", keep.display()))?;
    }
    result
}

pub(super) async fn lines_undo(State(app): State<Arc<App>>) -> Api {
    app.lines_free()?;
    let dir = app.edit_dir()?;
    let keep = dir.join(LINES_BEFORE);
    let lines = dir.join("derived/chunks.json");
    fs::copy(&keep, &lines).map_err(|e| refuse(format!("no earlier lines to go back to: {e}")))?;
    let _ = fs::remove_file(&keep);
    edit::transcript(&mut app.ctx().map_err(refuse)?).map_err(refuse)?;
    project(State(app)).await
}

pub(super) async fn split(State(app): State<Arc<App>>, Json(req): Json<SplitReq>) -> Api {
    app.start("split", move |ctx| {
        keeping_lines(ctx, |ctx| edit::split(ctx, req.chunk).map(drop))
    })
}

/// The model that reads the transcript lists the words written wrong.
/// Not a job: it only writes `spelling.json`, so it need not wait for an export to end.
pub(super) async fn spell_check(State(app): State<Arc<App>>) -> Api {
    let mut ctx = app.ctx().map_err(refuse)?;
    tokio::task::spawn_blocking(move || spell::check(&mut ctx))
        .await
        .map_err(refuse)?
        .map_err(refuse)?;
    project(State(app)).await
}

#[derive(Deserialize)]
pub(super) struct SpellReq {
    /// The found word that starts at this source second: write `to` in its place, or with
    /// none put back the word as heard.
    pub(super) s: Option<f64>,
    pub(super) to: Option<String>,
    /// A word that is right as it is: not shown again in this project.
    pub(super) skip: Option<String>,
    /// Show every skipped word again.
    #[serde(default)]
    pub(super) unskip: bool,
}

pub(super) async fn spell_word(State(app): State<Arc<App>>, Json(req): Json<SpellReq>) -> Api {
    // ponytail: beside the assistant too, which seldom writes the lines. Should it hear a
    // stretch again in that moment, the later writer wins; a lock on the lines if that shows.
    app.lines_free()?;
    let dir = app.dir().map_err(refuse)?;
    if let Some(s) = req.s {
        let mut ctx = app.ctx().map_err(refuse)?;
        spell::fix(&mut ctx, s, req.to.as_deref()).map_err(refuse)?;
    } else if req.unskip || req.skip.is_some() {
        spell::skip(&dir, req.skip.as_deref()).map_err(refuse)?;
    }
    project(State(app)).await
}
