//! From a recording to a project that can be edited: the steps of the pipeline, by hand.

use super::*;

#[derive(Deserialize)]
pub(super) struct PrepareReq {
    /// Find the lines again even when they are up to date.
    #[serde(default)]
    pub(super) redo: bool,
    /// Run these steps again, whatever their state, and no others.
    #[serde(default)]
    pub(super) only: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct KeepReq {
    pub(super) names: Vec<String>,
}

/// Steps taken as up to date as they stand: they do not run again at the next Begin.
pub(super) async fn keep_steps(State(app): State<Arc<App>>, Json(req): Json<KeepReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let stages: Vec<_> = ac_post::STAGES
        .into_iter()
        .filter(|s| req.names.iter().any(|n| n == s.name()))
        .collect();
    ac_post::keep(&ctx, &stages).map_err(refuse)?;
    settings(State(app)).await
}

/// The pipeline (only the stages whose inputs changed run), then the lines.
pub(super) async fn prepare(State(app): State<Arc<App>>, Json(req): Json<PrepareReq>) -> Api {
    app.start("prepare", move |ctx| {
        if req.only.is_empty() {
            ac_post::run(ctx, &ac_post::Options::default())?;
        }
        for only in ac_post::STAGES {
            if req.only.iter().any(|n| n == only.name()) {
                let opts = ac_post::Options {
                    only: Some(only),
                    ..Default::default()
                };
                ac_post::run(ctx, &opts)?;
            }
        }
        let redo = req.redo || edit::chunks_stale(ctx);
        let heard = crate::board_cmd::heard_clips(ctx);
        keeping_lines(ctx, |ctx| {
            edit::chunks(ctx, redo)?;
            let home = ctx.home.clone();
            crate::board_cmd::voiceover(&home, ctx, &heard, true)?;
            edit::terms(ctx)
        })?;
        // The pipeline writes the transcript from its own hearing: the lines are it, and
        // what it found sentence by sentence (emotion, voice) is found again for them.
        if edit::transcript(ctx)? {
            ac_post::rejudge(ctx)?;
        }
        Ok(())
    })
}

/// Whether the shift was measured against YouTube's copy, and the match was clear.
pub(super) fn measured(ctx: &Ctx) -> bool {
    ac_post::read_json::<Value>(&ctx.derived("calibration.json"))
        .is_ok_and(|c| c["accepted"] == true)
}

/// Measures the shift of the times on the video: fetches the start of YouTube's copy and
/// finds it in the recording. Whatever `post.use_vod` says: it was asked for here.
pub(super) async fn calibrate(State(app): State<Arc<App>>) -> Api {
    app.start("calibrate", |ctx| {
        let was = std::mem::replace(&mut ctx.config.post.use_vod, true);
        let ran = [ac_post::Stage::Vod, ac_post::Stage::Calibrate]
            .into_iter()
            .try_for_each(|only| {
                let opts = ac_post::Options {
                    only: Some(only),
                    ..Default::default()
                };
                ac_post::run(ctx, &opts).map(drop)
            });
        ctx.config.post.use_vod = was;
        ran?;
        if measured(ctx) {
            Ok(())
        } else {
            Err(
                "YouTube's copy did not match the recording clearly. The shift stays as it was."
                    .into(),
            )
        }
    })
}
