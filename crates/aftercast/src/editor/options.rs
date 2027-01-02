//! The settings of the open project and the keys of its services.

use super::*;

/// The switches of the pipeline, where every stage stands and the Groq keys (their last four
/// characters only).
pub(super) async fn settings(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let p = &ctx.config.post;
    let lines = ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json")).ok();
    let cuts = edit::load(&ctx.place).map_err(refuse)?;
    let keys: Vec<String> = keys(&ctx.config)
        .unwrap_or_default()
        .iter()
        .map(|k| {
            k.chars()
                .rev()
                .take(4)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        })
        .collect();
    let (series, _) = ac_core::series::names(&app.home, &ctx.config, &ctx.session.meta.series);
    let (_, own) =
        SeriesPost::of(&app.home, &ctx.config, &ctx.session.meta.series).map_err(refuse)?;
    let stream = is_stream(&ctx.session);
    // Whether there is a picture to take frames of. Before the recording is taken in: a
    // stream has one, a project when a file of its is not sound alone by its name.
    let sound = |path: &str| {
        let ext = Path::new(path).extension().unwrap_or_default();
        ["mp3", "m4a", "wav", "flac", "opus", "ogg", "aac"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    };
    let picture = ctx.master().map_or_else(
        |_| stream || ctx.recordings.iter().any(|r| !sound(&r.path)),
        |m| m.width > 0,
    );
    let steps: Vec<Value> = ac_post::steps(&ctx)
        .into_iter()
        .map(|(stage, state)| json!({ "name": stage.name(), "state": state }))
        .collect();
    Ok(Json(json!({
        "series": series,
        "stream": stream,
        "picture": picture,
        "steps": steps,
        "use_vod": p.use_vod,
        "frames": p.frames,
        "ocr": p.ocr,
        "first_edit": own.first_edit.unwrap_or(false),
        "clean": p.clean,
        "correct": p.correct,
        "timecode": ctx.config.app.timecode,
        "emotion": p.emotion,
        "voice": p.voice,
        "online": p.transcriber == Transcriber::Groq,
        "model": ctx.whisper_model(),
        "models": MODELS,
        "online_models": &MODELS[..GROQ_MODELS],
        "text_model": p.groq_text_model,
        "text_models": TEXT_MODELS,
        "agent_models": AGENT_MODELS,
        "language": ctx.language(),
        "keys": keys,
        "pauses": { "max_s": cuts.pause_max_s, "speed": cuts.pause_speed },
        "loudness": cuts.loudness,
        "lines": lines.map(|l| json!({
            "count": l.chunks.len(),
            "model": l.model,
            "stale": edit::chunks_stale(&ctx),
        })),
    })))
}

#[derive(Deserialize)]
pub(super) struct SettingsReq {
    pub(super) clean: Option<bool>,
    pub(super) correct: Option<bool>,
    pub(super) emotion: Option<bool>,
    pub(super) voice: Option<bool>,
    pub(super) use_vod: Option<bool>,
    pub(super) frames: Option<bool>,
    pub(super) ocr: Option<bool>,
    /// Claude makes the first edit once a project of the series is prepared.
    pub(super) first_edit: Option<bool>,
    pub(super) online: Option<bool>,
    pub(super) model: Option<String>,
    pub(super) language: Option<String>,
    /// From how many letters a second on a caption is quick to read.
    pub(super) reading: Option<f64>,
    /// The language sounds are written down in.
    pub(super) sound_words: Option<String>,
    /// The Groq model that reads the transcript; empty: the local one.
    pub(super) text_model: Option<String>,
}

pub(super) async fn set_settings(State(app): State<Arc<App>>, Json(req): Json<SettingsReq>) -> Api {
    use config::Value::{Bool, Text};
    // What is chosen in a project is its series' choice: `aftercast.toml` stays as it is.
    let mut values: Vec<(&str, Option<config::Value>)> = [
        ("clean", req.clean),
        ("correct", req.correct),
        ("emotion", req.emotion),
        ("voice", req.voice),
        ("use_vod", req.use_vod),
        ("frames", req.frames),
        ("ocr", req.ocr),
        ("first_edit", req.first_edit),
    ]
    .into_iter()
    .filter_map(|(key, on)| Some((key, Some(Bool(on?)))))
    .collect();
    if let Some(online) = req.online {
        let name = if online { "groq" } else { "faster-whisper" };
        values.push(("transcriber", Some(Text(name.into()))));
    }
    if let Some(n) = req.reading {
        values.push(("reading", Some(config::Value::Float(n))));
    }
    if let Some(code) = req.sound_words {
        values.push(("sound_words", Some(Text(language_code(&code)?))));
    }
    if let Some(model) = req.text_model {
        if !model.is_empty() && !TEXT_MODELS.contains(&model.as_str()) {
            return Err(refuse(format!("no model {model}")));
        }
        values.push(("groq_text_model", Some(Text(model))));
    }
    // The model and the language are the series' too: a project that had its own follows
    // its series from here on.
    let mut session = Session::open(&app.dir().map_err(refuse)?).map_err(refuse)?;
    let own = (
        session.meta.whisper_model.take(),
        session.meta.language.take(),
    );
    if let Some(model) = req.model {
        if !MODELS.contains(&model.as_str()) {
            return Err(refuse(format!("no model {model}")));
        }
        values.push(("whisper_model", Some(Text(model))));
    } else {
        session.meta.whisper_model = own.0;
    }
    if let Some(language) = req.language {
        values.push(("language", Some(Text(language_code(&language)?))));
    } else {
        session.meta.language = own.1;
    }
    keep_for_series(&app, values)?;
    session.save().map_err(refuse)?;
    settings(State(app)).await
}

/// Writes what was chosen in the open project to its series' `post.toml`.
pub(super) fn keep_for_series(
    app: &App,
    values: Vec<(&str, Option<config::Value>)>,
) -> std::result::Result<(), (StatusCode, String)> {
    if values.is_empty() {
        return Ok(());
    }
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let session = Session::open(&app.dir().map_err(refuse)?).map_err(refuse)?;
    let (file, _) = SeriesPost::of(&app.home, &config, &session.meta.series).map_err(refuse)?;
    SeriesPost::save(&file, values).map_err(refuse)
}

/// A project with no edit yet starts with the pause rule and the loudness last chosen in
/// its series.
pub(super) fn seed_edit(app: &App) {
    let Ok(ctx) = app.ctx() else { return };
    if ctx.dir.join(EDIT_FILES[0]).exists() {
        return;
    }
    let Ok((_, own)) = SeriesPost::of(&app.home, &ctx.config, &ctx.session.meta.series) else {
        return;
    };
    if own.pause_max_s.is_some() {
        let _ = edit::set_pauses(&ctx.dir, own.pause_max_s, own.pause_speed);
    }
    if own.loudness.is_some() {
        let _ = edit::set_loudness(&ctx.dir, own.loudness);
    }
}

/// A language as the transcriber takes it: a code like `hi`, or `auto`.
pub(super) fn language_code(text: &str) -> std::result::Result<String, (StatusCode, String)> {
    let code = text.trim().to_lowercase();
    if code == "auto"
        || (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_lowercase())
    {
        Ok(code)
    } else {
        Err(refuse("a language is a code like hi or en, or auto"))
    }
}

/// The Groq keys, one a line in the secret `post.groq_keys` names.
pub(super) fn keys(config: &Config) -> std::result::Result<Vec<String>, String> {
    Ok(secret::resolve(&config.post.groq_keys)?
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
        .collect())
}

#[derive(Deserialize)]
pub(super) struct KeysReq {
    pub(super) add: Option<String>,
    /// Position in the list, from 0.
    pub(super) remove: Option<usize>,
}

pub(super) async fn set_keys(State(app): State<Arc<App>>, Json(req): Json<KeysReq>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let Some(name) = config.post.groq_keys.strip_prefix("keyring:") else {
        return Err(refuse(
            "post.groq_keys is not kept in the keyring: change the keys where it points",
        ));
    };
    let mut all = keys(&config).map_err(refuse)?;
    if let Some(key) = req
        .add
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
    {
        if key.contains(char::is_whitespace) {
            return Err(refuse("a key has no spaces: add them one at a time"));
        }
        if !all.contains(&key) {
            all.push(key);
        }
    }
    if let Some(i) = req.remove.filter(|i| *i < all.len()) {
        all.remove(i);
    }
    secret::store(name, &all.join("\n")).map_err(refuse)?;
    settings(State(app)).await
}
