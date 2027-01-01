//! The assistant: its conversations, and a turn of Claude Code or of a model at Groq.

use super::*;

/// The talk with the assistant: `ai/assistant.json`.
pub(super) const CHAT: &str = "ai/assistant.json";

/// The pictures sent in the talks.
pub(super) const CHAT_PICTURES: &str = "ai/chat";

/// The skills the assistant works by, the same text Claude Code loads.
use crate::skills_cmd::{
    BOARD as BOARD_SKILL, CLIPS as CLIPS_SKILL, EDIT as SKILL, MOTION as MOTION_SKILL,
    MOTION_REFERENCES,
};

/// What Claude Code may use here: `aftercast` commands, reading, and writing in the
/// project's `ai` folder (the videos it suggests), nothing else.
pub(super) const TOOLS: &str = "Bash,PowerShell,Read,Grep,Glob,Write,Edit";

pub(super) const ALLOWED: &str =
    "Bash(aftercast *),PowerShell(aftercast *),Read,Grep,Glob,Write(ai/**),Edit(ai/**)";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Chat {
    /// Claude Code's session, so the next turn goes on from this one.
    pub(super) session: Option<String>,
    pub(super) turns: Vec<Turn>,
}

/// What the owner asked and what came of it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Turn {
    pub(super) prompt: String,
    /// The pictures sent with it, by their names in [`CHAT_PICTURES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) pictures: Vec<String>,
    /// The stretch it was asked about, in source seconds.
    pub(super) range: Option<[f64; 2]>,
    pub(super) steps: Vec<Step>,
    pub(super) reply: String,
    /// The edits it made, by id.
    pub(super) ops: Vec<u32>,
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) stopped: bool,
    pub(super) cost_usd: Option<f64>,
}

/// One thing the assistant said (`say`) or ran (`run`) on the way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Step {
    pub(super) kind: String,
    pub(super) text: String,
}

/// What a line of `claude -p --output-format stream-json` adds to the turn. Returns the
/// session id the line names.
pub(super) fn heard(line: &str, turn: &mut Turn) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    let step = |kind: &str, text: &str| Step {
        kind: kind.into(),
        text: text.trim().into(),
    };
    match v["type"].as_str() {
        Some("assistant") => {
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                let input = &block["input"];
                match block["type"].as_str() {
                    Some("text") => {
                        turn.steps
                            .push(step("say", block["text"].as_str().unwrap_or("")));
                    }
                    Some("tool_use") => turn.steps.push(match input["command"].as_str() {
                        Some(command) => step("run", command),
                        // Reading: the file's name says enough.
                        None => step(
                            "run",
                            &["file_path", "path", "pattern"]
                                .iter()
                                .find_map(|k| input[*k].as_str())
                                .map_or_else(
                                    || "read".to_owned(),
                                    |p| {
                                        let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
                                        format!("read {name}")
                                    },
                                ),
                        ),
                    }),
                    _ => {}
                }
            }
            turn.steps.retain(|s| !s.text.is_empty());
        }
        Some("result") => {
            let text = v["result"].as_str().unwrap_or("").trim();
            // Its last words are the answer, not a step on the way.
            if turn
                .steps
                .last()
                .is_some_and(|s| s.kind == "say" && s.text == text)
            {
                turn.steps.pop();
            }
            turn.reply = text.to_owned();
            turn.cost_usd = v["total_cost_usd"].as_f64();
            if v["is_error"] == true {
                turn.error = Some(text.to_owned());
            }
        }
        _ => {}
    }
    v["session_id"].as_str().map(str::to_owned)
}

/// Earlier talks with Claude, one file each, named by when they were put away.
pub(super) const CHATS: &str = "ai/chats";

/// Puts the talk away among the earlier ones, so that the next question starts a new one.
pub(super) fn shelve(dir: &Path) -> std::result::Result<(), String> {
    let file = dir.join(CHAT);
    let Ok(talk) = ac_post::read_json::<Chat>(&file) else {
        return Ok(());
    };
    if talk.turns.is_empty() {
        return fs::remove_file(&file).map_err(|e| e.to_string());
    }
    let to = dir.join(CHATS);
    fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    let name = format!("{}.json", ac_core::time::Timestamp::now().unix_ms());
    fs::rename(&file, to.join(name)).map_err(|e| e.to_string())
}

/// The earlier talks, the latest first: id, what was first asked, how many questions.
pub(super) fn chats_of(dir: &Path) -> Vec<Value> {
    let mut ids: Vec<String> = fs::read_dir(dir.join(CHATS))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_owned()))
        .collect();
    ids.sort();
    ids.into_iter()
        .rev()
        .filter_map(|id| {
            let talk: Chat =
                ac_post::read_json(&dir.join(CHATS).join(format!("{id}.json"))).ok()?;
            let first = talk.turns.first()?.prompt.clone();
            Some(json!({ "id": id, "title": first, "turns": talk.turns.len() }))
        })
        .collect()
}

pub(super) async fn chats(State(app): State<Arc<App>>) -> Api {
    Ok(Json(json!(chats_of(&app.dir().map_err(refuse)?))))
}

#[derive(Deserialize)]
pub(super) struct ChatsReq {
    /// Put the talk away and start a new one.
    #[serde(default)]
    pub(super) new: bool,
    /// Go on with an earlier talk: the present one is put away.
    pub(super) open: Option<String>,
    /// Take an earlier talk away (to `.trash/chats`).
    pub(super) remove: Option<String>,
}

pub(super) async fn set_chats(State(app): State<Arc<App>>, Json(req): Json<ChatsReq>) -> Api {
    let dir = app.dir().map_err(refuse)?;
    if app.turn().is_some() {
        return Err(refuse("Claude is at work: wait for it, or stop it"));
    }
    let file = |id: &str| {
        (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .then(|| dir.join(CHATS).join(format!("{id}.json")))
            .filter(|p| p.exists())
            .ok_or_else(|| refuse("no such chat"))
    };
    if let Some(id) = &req.remove {
        let from = file(id)?;
        let to = dir.join(".trash/chats");
        fs::create_dir_all(&to).map_err(refuse)?;
        fs::rename(&from, to.join(format!("{id}.json"))).map_err(refuse)?;
    }
    if let Some(id) = &req.open {
        let from = file(id)?;
        shelve(&dir).map_err(refuse)?;
        fs::rename(&from, dir.join(CHAT)).map_err(refuse)?;
    } else if req.new {
        shelve(&dir).map_err(refuse)?;
    }
    Ok(Json(json!(chats_of(&dir))))
}

/// The talk so far, the turn in progress last, and whether Claude Code is there to ask.
pub(super) async fn chat(State(app): State<Arc<App>>) -> Json<Value> {
    let mut turns = app
        .dir()
        .ok()
        .and_then(|d| ac_post::read_json::<Chat>(&d.join(CHAT)).ok())
        .unwrap_or_default()
        .turns;
    let live = app.turn().clone();
    let running = live.is_some();
    turns.extend(live);
    // How many edits there are now: the page shows the assistant's cuts as they come.
    let ops = app
        .dir()
        .ok()
        .and_then(|d| edit::load(&d).ok())
        .map_or(0, |c| c.ops.len());
    Json(json!({ "claude": app.claude(), "turns": turns, "running": running, "ops": ops }))
}

#[derive(Deserialize)]
pub(super) struct AskVideo {
    pub(super) id: String,
    pub(super) at: f64,
    pub(super) layer: Option<String>,
}

/// Where the owner is in the edit as they ask.
#[derive(Deserialize)]
pub(super) struct Here {
    /// The playhead: second of the recording.
    pub(super) at: f64,
    /// The same, as second of the edit.
    pub(super) edit: f64,
    /// The clips picked on the timeline, by id.
    #[serde(default)]
    pub(super) picked: Vec<String>,
}

/// [`Here`] in words: the time, the line that is said, the clips under the playhead (the
/// front one first) and the ones picked.
pub(super) fn whereabouts(
    here: &Here,
    seq: &ac_render::seq::Sequence,
    lines: &[edit::Chunk],
) -> String {
    let mut out = format!(
        "The playhead is at {{{{{}}}}} (source second {:.2}; the owner's player shows {}).",
        edit::clock(here.at),
        here.at,
        edit::clock(here.edit)
    );
    if let Some((n, c)) = (lines.iter().enumerate())
        .rfind(|(_, c)| c.start <= here.at && here.at < c.end && !c.is_noise())
    {
        out.push_str(&format!(
            " The line there is C{}: {}.",
            n + 1,
            c.text.trim()
        ));
    }
    let name = |c: &ac_render::seq::Clip| {
        let what = match (&c.asset, &c.file) {
            _ if !c.text.is_empty() => format!("the title {:?}", c.text),
            (_, Some(f)) => format!("file {f}"),
            (Some(a), _) => format!("asset {a}"),
            _ => "nothing".into(),
        };
        let label = if c.label.is_empty() { "" } else { ", " };
        format!(
            "`{}` on track {} ({:.2} to {:.2} s, {what}{label}{})",
            c.id, c.track, c.start, c.end, c.label
        )
    };
    let under: Vec<String> = seq
        .tracks
        .iter()
        .flat_map(|t| seq.clips.iter().filter(|c| c.track == t.id))
        .filter(|c| c.start <= here.at && here.at < c.end)
        .map(name)
        .collect();
    if !under.is_empty() {
        out.push_str(&format!(" Clips under it: {}.", under.join("; ")));
    }
    let picked: Vec<String> = seq
        .clips
        .iter()
        .filter(|c| here.picked.contains(&c.id))
        .map(name)
        .collect();
    if !picked.is_empty() {
        out.push_str(&format!(" Picked in the page: {}.", picked.join("; ")));
    }
    out.push_str(
        " \"This clip\" or \"here\" means the picked one, else the one under the playhead. \
         Say nothing of this when the ask is about something else.\n\n",
    );
    out
}

#[derive(Deserialize)]
pub(super) struct AskReq {
    pub(super) prompt: String,
    /// The times written in it, each with the second of the recording it stands for: the
    /// owner reads them off a player that shows the edited video.
    #[serde(default)]
    pub(super) times: Vec<(String, f64)>,
    /// Pictures put in the ask, in base64.
    #[serde(default)]
    pub(super) pictures: Vec<String>,
    pub(super) range: Option<[f64; 2]>,
    /// The playhead and what is picked, always sent.
    pub(super) here: Option<Here>,
    /// Asked from Videos: the video open there, the playhead in it, the layer in hand.
    pub(super) video: Option<AskVideo>,
    /// Asked from Motion: the animation open there (`ai/motion/<name>`).
    pub(super) motion: Option<String>,
    /// The playhead in it, in seconds.
    pub(super) motion_at: Option<f64>,
    /// Asked from the storyboard: the assistant works by the board skill alone.
    #[serde(default)]
    pub(super) board: bool,
    /// Which Claude: sonnet (when none is named), opus or haiku. Or `groq:<model>`, one of
    /// [`AGENT_MODELS`]: then Groq answers, with the tools of `agent`.
    pub(super) model: Option<String>,
    /// Start a new talk: what was said before is forgotten (the edits stay).
    #[serde(default)]
    pub(super) fresh: bool,
}

pub(super) async fn ask(State(app): State<Arc<App>>, Json(req): Json<AskReq>) -> Api {
    match req.model.as_deref().and_then(|m| m.strip_prefix("groq:")) {
        Some(m) if !AGENT_MODELS.contains(&m) => return Err(refuse("no such model")),
        Some(_) if !req.pictures.is_empty() => {
            return Err(refuse("a Groq model cannot see pictures: choose Claude"));
        }
        Some(_) => {}
        None if app.claude().is_none() => {
            return Err(refuse(
                "Claude Code was not found on this computer: install it, or choose a Groq model",
            ));
        }
        None => {}
    }
    if req.prompt.trim().is_empty() && req.pictures.is_empty() {
        return Err(refuse("ask something"));
    }
    let pictures = pictures_of(&req.pictures).map_err(refuse)?;
    let dir = app.dir().map_err(refuse)?;
    if !dir.join("derived/chunks.json").exists() {
        return Err(refuse(
            "prepare the project first: there are no lines to edit yet",
        ));
    }
    let worker = Arc::clone(&app);
    app.start("assistant", move |ctx| {
        assistant(&worker, ctx, &req, &pictures)
    })
}

/// The pictures sent with an ask, as bytes and the ending of their files.
pub(super) fn pictures_of(
    sent: &[String],
) -> std::result::Result<Vec<(Vec<u8>, &'static str)>, String> {
    if sent.len() > 8 {
        return Err("at most 8 pictures at once".into());
    }
    let read = |data: &String| {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "a picture could not be read")?;
        let kind = match bytes.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, 0xff, ..] => "jpg",
            [b'G', b'I', b'F', b'8', ..] => "gif",
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => "webp",
            _ => return Err("only PNG, JPEG, GIF and WebP pictures can be sent"),
        };
        Ok((bytes, kind))
    };
    (sent
        .iter()
        .map(read)
        .collect::<std::result::Result<_, &str>>())
    .map_err(Into::into)
}

/// A picture of the talk, for the page to show.
pub(super) async fn chat_picture(
    State(app): State<Arc<App>>,
    axum::extract::Path(name): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    let plain = name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    match app.dir() {
        Ok(dir) if plain && !name.contains("..") => {
            file(&dir.join(CHAT_PICTURES).join(name), &headers)
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// How the assistant writes a time, so that the page can show it as the player does.
pub(super) const TIMES: &str = "\n\nTimes: commands print and take times of the recording. The owner sees \
    the edited video, where cuts make every time earlier, so a time of the recording means \
    nothing to them. Write each time in your answer in double braces, as the time of the \
    recording: `{{12:05.4}}` or, in seconds, `{{725.4}}`. The page turns it into the time the \
    owner sees, and a press puts the playhead there. Never write a time of the recording \
    without the braces, and never work out a time of the edit yourself.";

/// One turn: Claude Code in the project folder until it answers. Its cuts are ordinary edits
/// (it runs `aftercast edit`), so the page shows them and each can be undone.
pub(super) fn assistant(
    app: &App,
    ctx: &mut Ctx,
    req: &AskReq,
    pictures: &[(Vec<u8>, &'static str)],
) -> std::result::Result<(), String> {
    let file = ctx.dir.join(CHAT);
    if req.fresh {
        shelve(&ctx.dir)?;
    }
    let mut talk = ac_post::read_json::<Chat>(&file).unwrap_or_default();
    let ids = |dir: &Path| -> std::result::Result<Vec<u32>, String> {
        Ok(edit::load(dir)?.ops.iter().map(|o| o.id).collect())
    };
    let before = ids(&ctx.dir)?;
    let name = ctx.session.name();
    let mut prompt = String::new();
    if let Some([a, b]) = req.range {
        prompt = format!(
            "The owner selected {{{{{}}}}} to {{{{{}}}}} (source seconds {a:.2} to {b:.2}). \
             This is about that stretch only.\n\n",
            edit::clock(a),
            edit::clock(b)
        );
    }
    if let Some(v) = &req.video {
        prompt = format!(
            "The owner is in Video, looking at the video `{}`, {:.1} s into it{}. This is about \
             that video unless they say otherwise. Change it with `aftercast video` and look \
             at a frame of what you made before you report.\n\n",
            v.id,
            v.at,
            v.layer
                .as_deref()
                .map(|l| format!(", with the layer `{l}` in hand"))
                .unwrap_or_default()
        );
    }
    if let Some(m) = &req.motion {
        prompt = if m.is_empty() {
            "The owner is in Motion, which has no animation yet: this is for a new one.\n\n".into()
        } else {
            format!(
                "The owner is in Motion, looking at the animation `ai/motion/{m}`, {:.2} s into \
                 it. This is about it unless they say otherwise, and the times you give are \
                 minutes and seconds of the animation.\n\n",
                req.motion_at.unwrap_or(0.0)
            )
        };
    }
    if let Some(here) = req.here.as_ref().filter(|_| req.motion.is_none()) {
        let seq = ac_render::seq::load(&ctx.place).unwrap_or_default();
        let lines = ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json"));
        let lines = lines.map(|l| l.chunks).unwrap_or_default();
        prompt.push_str(&whereabouts(here, &seq, &lines));
    }
    if !req.times.is_empty() {
        prompt.push_str("The times the owner writes are the player's, of what it shows now:");
        for (t, at) in &req.times {
            let clock = edit::clock(*at);
            prompt.push_str(&format!(" {t} is {{{{{clock}}}}} (source second {at:.2});"));
        }
        prompt.push_str("\n\n");
    }
    let mut names = Vec::new();
    if !pictures.is_empty() {
        let to = ctx.dir.join(CHAT_PICTURES);
        fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        prompt.push_str("The owner sent pictures with this. Read each one first:");
        let stamp = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis());
        for (i, (bytes, kind)) in pictures.iter().enumerate() {
            let name = format!("{stamp}-{i}.{kind}");
            fs::write(to.join(&name), bytes).map_err(|e| e.to_string())?;
            prompt.push_str(&format!(" `{}`", to.join(&name).display()));
            names.push(name);
        }
        prompt.push_str("\n\n");
    }
    if req.motion.is_none() {
        prompt.push_str(
            "Write every time in your answer in double braces, `{{4:46.8}}`, as the recording \
             has it, whatever was done earlier in this talk. The owner sees it as their \
             player's time, so do not add which clock it is of.\n\n",
        );
    }
    prompt.push_str(req.prompt.trim());
    // The skill without its front matter, and where this run differs from a terminal.
    let body = |skill: &'static str| skill.splitn(3, "---").nth(2).unwrap_or(skill).trim();
    let (skill, clips) = (body(SKILL), body(CLIPS_SKILL));
    let motion_dir = ctx.home.join("state/skills/aftercast-motion");
    std::fs::create_dir_all(motion_dir.join("references")).map_err(|e| e.to_string())?;
    std::fs::write(motion_dir.join("SKILL.md"), MOTION_SKILL).map_err(|e| e.to_string())?;
    for (name, text) in MOTION_REFERENCES {
        std::fs::write(motion_dir.join("references").join(name), text)
            .map_err(|e| e.to_string())?;
    }
    let board_skill = ctx.home.join("state/skills/aftercast-board/SKILL.md");
    std::fs::create_dir_all(board_skill.parent().expect("has a parent"))
        .map_err(|e| e.to_string())?;
    std::fs::write(&board_skill, BOARD_SKILL).map_err(|e| e.to_string())?;
    // Motion graphics come in full only when asked from the Motion view; anywhere else the
    // assistant is told where the skill is, and reads it if the ask turns out to need it.
    let motion = if req.motion.is_some() {
        format!("\n\n{}", body(MOTION_SKILL))
    } else {
        String::new()
    };
    let refs = motion_dir.display();
    let system = if req.board {
        format!(
            "{}\n\n## In the editor\n\n\
             The owner started you from the aftercast editor, on the project `{name}`. Pass \
             `--session {name}` to every aftercast command. The timeline shows in the page as \
             you change it, and the owner moves, swaps and trims clips there. Only aftercast \
             commands, reading files and writing under `ai/` are allowed. Never render \
             without `--draft`. The motion skill, for an animation a scene needs, is \
             `{refs}/SKILL.md`.",
            body(BOARD_SKILL)
        )
    } else {
        format!(
            "{skill}\n\n{clips}{motion}\n\n## In the editor\n\n\
         The owner started you from the aftercast editor, on the project `{name}`. Pass \
         `--session {name}` to every aftercast command. The owner watches the edit in the \
         page: each cut shows there at once and can be undone there. Commands do not render \
         here and you never run `aftercast edit render`: the owner exports from the page. \
         Only aftercast commands and reading files are allowed. Do what was asked and no \
         more; a question is answered, not acted on. End with a short report in plain text \
         (no tables, no headings): what you cut and why, and what you left alone because you \
         were unsure, with chunk numbers and times. \
         When asked for shorts, clips or topic videos: you are in the project's folder and \
         there is no MCP here; keep the videos already in `ai/suggestions.json` unless told to \
         replace them, check with `aftercast render {name} --dry-run`, and never render: the \
         owner looks at each one in the page's Video view and exports from there. Report \
         them as a plain list (title, length, where it starts, why), no table. \
         Chapters of a stream are changed with `aftercast chapter --session {name}` \
         (`list`, `add --at <recording seconds> \"title\"`, `move <id> --at <seconds>`, \
         `rename <id> \"title\"`, `rm <id>`); the owner sends the description to YouTube \
         from the page, you never do. To see what was on screen, read the frames in \
         `derived/frames` (`derived/frames.json` says when each was taken). \
         Motion graphics (an animation, a promo, a logo reveal, animated text): the skill is \
         `{refs}/SKILL.md`, read it first if it is not above, and its `references/...` are in \
         `{refs}/references`. Each animation is a folder `ai/motion/<name>` (`aftercast motion \
         new ai/motion/<name> --project {name}` for one timed to this project's voice). Show \
         the storyboard and stop: the \
         owner approves it in the page's Motion view, which then tells you. Render only \
         `--draft` unless asked; the owner watches and exports from the Motion view. \
         Clips on the timeline (`ai/timeline.json`: pictures, overlays, sounds): \
         `aftercast board show` lists them. To put something else in a clip's place, find it \
         with `aftercast assets find --project \"words\"` and run `aftercast board swap \
         <clip id> <asset id>`: its times and place stay. The rest of it is in \
         `{board}`.",
            board = board_skill.display()
        )
    };
    let system = if req.motion.is_some() {
        system
    } else {
        system + TIMES
    };
    // The commands it runs are this very program, on this home and config.
    let exe = crate::cli_exe().map_err(|e| e.to_string())?;
    let mut path = vec![exe.parent().unwrap_or(Path::new(".")).to_path_buf()];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path = std::env::join_paths(path).map_err(|e| e.to_string())?;
    let text = |p: &Path| p.to_string_lossy().into_owned();
    ctx.env = vec![
        ("PATH".into(), path.to_string_lossy().into_owned()),
        ("AFTERCAST_HOME".into(), text(ctx.home.root())),
        ("AFTERCAST_CONFIG".into(), text(&app.config_path)),
        (edit::NO_RENDER_ENV.into(), "1".into()),
    ];
    *app.turn() = Some(Turn {
        prompt: req.prompt.trim().to_owned(),
        pictures: names,
        range: req.range,
        ..Turn::default()
    });
    let dir = ctx.dir.clone();
    let mut session = None;
    ctx.begin_task("assistant", ctx.derived("logs/assistant.log"));
    let groq = req.model.as_deref().and_then(|m| m.strip_prefix("groq:"));
    let run = keeping_lines(ctx, |ctx| {
        let Some(model) = groq else {
            let mut args = vec![
                "-p".to_owned(),
                prompt,
                // Named every time: whatever the owner's own Claude Code is set to stays out of it.
                "--model".into(),
                match req.model.as_deref() {
                    Some(m @ ("opus" | "haiku")) => m.into(),
                    _ => "sonnet".into(),
                },
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
                // The owner's own Claude Code setup (plugins, hooks, memory) stays out of it: the
                // same instructions and tools every time.
                "--safe-mode".into(),
                "--tools".into(),
                TOOLS.into(),
                "--allowedTools".into(),
                ALLOWED.into(),
                "--permission-mode".into(),
                "dontAsk".into(),
                "--append-system-prompt".into(),
                system,
            ];
            if let Some(id) = &talk.session {
                args.extend(["--resume".into(), id.clone()]);
            }
            return tool::run_lines_in(ctx, Some(&dir), "claude", &args, |line| {
                if let Some(turn) = app.turn().as_mut()
                    && let Some(id) = heard(line, turn)
                {
                    session = Some(id);
                }
            });
        };
        // Groq: what was asked and answered before is told again, the steps between are not.
        let past: Vec<(String, String)> = talk
            .turns
            .iter()
            .filter(|t| !t.reply.is_empty())
            .map(|t| (t.prompt.clone(), t.reply.clone()))
            .collect();
        // ponytail: one skill a question, picked by its words, since Groq's free allowance
        // has no room for both. Send both when the allowance is known to be large.
        let about_videos = req.video.is_some()
            || ["short", "clip", "video", "topic", "highlight"]
                .iter()
                .any(|w| req.prompt.to_lowercase().contains(w));
        let drop = if about_videos { skill } else { clips };
        let keys = keys(&ctx.config)?;
        let reply = agent::turn(
            &keys,
            model,
            &format!("{}\n\n{}", system.replacen(drop, "", 1), agent::NOTE),
            &past,
            &prompt,
            &dir,
            |args| {
                let mut out = String::new();
                let ran = tool::run_lines_in(ctx, Some(&dir), &exe.to_string_lossy(), args, |l| {
                    out.push_str(l);
                    out.push('\n');
                });
                if let Err(e) = ran {
                    out.push_str(&format!("failed: {e}"));
                }
                out
            },
            |kind: &str, text: &str| {
                if let Some(turn) = app.turn().as_mut() {
                    turn.steps.push(Step {
                        kind: kind.into(),
                        text: text.into(),
                    });
                }
            },
            || ctx.stopping(),
        )?;
        if let Some(turn) = app.turn().as_mut() {
            turn.reply = reply;
        }
        Ok(())
    });
    ctx.end();
    let mut turn = app.turn().take().unwrap_or_default();
    turn.ops = ids(&ctx.dir)?
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect();
    match &run {
        Err(_) if ctx.stopping() => turn.stopped = true,
        Err(e) if turn.error.is_none() => turn.error = Some(e.clone()),
        _ => {}
    }
    talk.session = session.or(talk.session);
    talk.turns.push(turn);
    ac_post::write_json(&file, &talk)?;
    run
}
