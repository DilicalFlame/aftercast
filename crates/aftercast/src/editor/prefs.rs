//! The app's settings: every setting the terminal's settings page has, read from and saved to
//! `aftercast.toml` with its comments kept; the bot's commands; the keys of other services;
//! what this computer has; and the add-ons.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::settings::{self, Kind as SettingKind, When};
use ac_core::config::{self, Config, Value as Saved};
use ac_server::plugins;
use ac_youtube::auth;
use ac_youtube::quota::QuotaGuard;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Api, App, refuse};
use crate::cli::KeySite;
use crate::doctor::{self, Status};
use crate::{motion_cmd, plugin_cmd, secret};

type Refused = (StatusCode, String);

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/prefs", get(all).post(set))
        .route("/api/prefs/command", post(command))
        .route("/api/prefs/keys", get(keys).post(change_keys))
        .route("/api/prefs/youtube", get(quota))
        .route("/api/prefs/youtube/leave", post(sign_out))
        .route("/api/prefs/disk", get(disk))
        .route("/api/prefs/mics", get(mics))
        .route("/api/prefs/check", get(check))
        .route("/api/prefs/open", post(open_it))
        .route("/api/addons", get(addons))
        .route("/api/addons/look", get(look).post(add))
        .route("/api/addons/on", post(turn))
        .route("/api/addons/remove", post(remove))
}

/// Runs what takes a while, or starts a runtime of its own, off the page's thread.
async fn apart<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, Refused> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(refuse)?
        .map_err(refuse)
}

fn plain(value: &Saved) -> Value {
    match value {
        Saved::Bool(b) => json!(b),
        Saved::Int(i) => json!(i),
        Saved::Float(f) => json!(f),
        Saved::Text(t) => json!(t),
        Saved::List(l) => json!(l),
    }
}

/// What the page sent for a setting, as the file keeps it.
fn read(kind: SettingKind, value: &Value) -> Result<Saved, String> {
    let wrong = || format!("{value} does not fit here");
    match kind {
        SettingKind::Bool => value.as_bool().map(Saved::Bool).ok_or_else(wrong),
        SettingKind::Int { min, max, .. } => match value.as_i64() {
            Some(n) if (min..=max).contains(&n) => Ok(Saved::Int(n)),
            Some(_) => Err(format!("From {min} to {max}")),
            None => Err("A whole number goes here".into()),
        },
        SettingKind::Float { min, max, .. } => match value.as_f64() {
            Some(n) if (min..=max).contains(&n) => Ok(Saved::Float(n)),
            Some(_) => Err(format!("From {min} to {max}")),
            None => Err("A number goes here".into()),
        },
        SettingKind::Text => (value.as_str())
            .map(|t| Saved::Text(t.trim().to_owned()))
            .ok_or_else(wrong),
        SettingKind::Choice(options) => (value.as_str())
            .filter(|t| options.contains(t))
            .map(|t| Saved::Text(t.to_owned()))
            .ok_or_else(wrong),
        SettingKind::List => serde_json::from_value::<Vec<String>>(value.clone())
            .map(|l| Saved::List(l.into_iter().filter(|t| !t.trim().is_empty()).collect()))
            .map_err(|_| wrong()),
    }
}

/// Every setting with its value, its default and what it may be.
async fn all(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let fresh = Config::default();
    let set: serde_json::Map<String, Value> = settings::all()
        .iter()
        .map(|s| {
            let mut one = json!({
                "value": plain(&(s.get)(&config)),
                "default": plain(&(s.get)(&fresh)),
                "label": s.label,
                "help": s.help,
                "when": match s.when {
                    When::Now => "now",
                    When::Restart | When::NextSession => "next",
                    When::NextPost => "post",
                },
            });
            let more = match s.kind {
                SettingKind::Bool => json!({ "kind": "bool" }),
                SettingKind::Int { min, max, step } => {
                    json!({ "kind": "number", "min": min, "max": max, "step": step })
                }
                SettingKind::Float { min, max, step } => {
                    json!({ "kind": "number", "min": min, "max": max, "step": step })
                }
                SettingKind::Text => json!({ "kind": "text" }),
                SettingKind::List => json!({ "kind": "list" }),
                SettingKind::Choice(options) => json!({ "kind": "choice", "options": options }),
            };
            let (one_map, more) = (one.as_object_mut().expect("an object"), more);
            one_map.extend(more.as_object().expect("an object").clone());
            (s.key.to_owned(), one)
        })
        .collect();
    let commands: Vec<Value> = (config.bot.commands.iter())
        .map(|(name, c)| json!({ "name": name, "text": c.text }))
        .collect();
    Ok(Json(json!({
        "set": set,
        "commands": commands,
        "file": app.config_path,
        "home": app.home.root(),
        "sessions": app.home.path(&config.paths.sessions),
    })))
}

#[derive(Deserialize)]
struct SetReq {
    key: String,
    /// `null` goes back to the default.
    value: Value,
}

async fn set(State(app): State<Arc<App>>, Json(req): Json<SetReq>) -> Api {
    let known = settings::all();
    let one = (known.iter().find(|s| s.key == req.key))
        .ok_or_else(|| refuse(format!("no setting {}", req.key)))?;
    let value = match &req.value {
        Value::Null => None,
        value => Some(read(one.kind, value).map_err(refuse)?),
    };
    if req.key.starts_with("hotkeys.")
        && let Some(Saved::Text(keys)) = &value
    {
        ac_capture::parse(&[(ac_capture::HotkeyAction::Mark, keys)])
            .map_err(|_| refuse(format!("{keys} cannot be a shortcut")))?;
    }
    config::set_value(&app.config_path, one.key, value).map_err(refuse)?;
    all(State(app)).await
}

#[derive(Deserialize)]
struct CommandReq {
    /// The command as it was called; a new one has none.
    was: Option<String>,
    /// Its name now; none takes it away.
    name: Option<String>,
    #[serde(default)]
    text: String,
}

/// Writes one of the bot's own commands, or takes it away.
async fn command(State(app): State<Arc<App>>, Json(req): Json<CommandReq>) -> Api {
    let mut keys: Vec<(String, Option<Saved>)> = Vec::new();
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let known = |name: &str| config.bot.commands.contains_key(name);
    let was = req.was.filter(|w| known(w));
    if let Some(name) = &req.name {
        let fits = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if name.is_empty() || !name.chars().all(fits) {
            return Err(refuse("A command is one word of letters and numbers"));
        }
        if was.as_ref() != Some(name) && known(name) {
            return Err(refuse(format!("There is a {name} already")));
        }
        if req.text.trim().is_empty() {
            return Err(refuse("It needs something to answer"));
        }
        let text = Saved::Text(req.text.trim().to_owned());
        keys.push((format!("bot.commands.{name}.text"), Some(text)));
        // Where it answers comes along to its new name.
        if let Some(reply) = (was.as_ref().filter(|w| *w != name))
            .and_then(|w| config::raw_value(&app.config_path, &format!("bot.commands.{w}.reply")))
            && let Some(reply) = reply.as_str()
        {
            let reply = Saved::Text(reply.to_owned());
            keys.push((format!("bot.commands.{name}.reply"), Some(reply)));
        }
    }
    if let Some(was) = was.filter(|w| req.name.as_ref() != Some(w)) {
        keys.push((format!("bot.commands.{was}"), None));
    }
    let changes = keys.iter().map(|(k, v)| (k.as_str(), v.clone()));
    config::set_values(&app.config_path, changes).map_err(refuse)?;
    all(State(app)).await
}

/// The services with a key of their own, and where the key is kept.
fn kept(config: &Config, site: &str) -> Result<String, Refused> {
    let entry = match site {
        "groq" => return Ok(config.post.groq_keys.clone()),
        "freesound" => KeySite::Freesound,
        "pixabay" => KeySite::Pixabay,
        "pexels" => KeySite::Pexels,
        "giphy" => KeySite::Giphy,
        _ => return Err(refuse(format!("no service {site}"))),
    };
    Ok(format!("keyring:{}", entry.entry()))
}

/// How many keys each service has. The keys themselves never leave the keyring.
async fn keys(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let mut out = serde_json::Map::new();
    for site in ["groq", "freesound", "pixabay", "pexels", "giphy"] {
        let found = secret::resolve(&kept(&config, site)?).unwrap_or_default();
        let count = found.map_or(0, |k| k.lines().filter(|l| !l.trim().is_empty()).count());
        out.insert(site.into(), json!(count));
    }
    Ok(Json(out.into()))
}

#[derive(Deserialize)]
struct KeysReq {
    site: String,
    /// A key more (Groq takes several, one a line), or none to forget them all.
    add: Option<String>,
}

async fn change_keys(State(app): State<Arc<App>>, Json(req): Json<KeysReq>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let place = kept(&config, &req.site)?;
    let name = (place.strip_prefix("keyring:")).ok_or_else(|| {
        refuse("The settings file keeps this key somewhere else: change it there")
    })?;
    let new = match req.add.as_deref().map(str::trim) {
        None => String::new(),
        Some(key) if key.is_empty() || key.contains(char::is_whitespace) => {
            return Err(refuse("A key is one word, with no spaces"));
        }
        Some(key) if req.site == "groq" => {
            let had = secret::resolve(&place).map_err(refuse)?.unwrap_or_default();
            let mut all: Vec<&str> = had.lines().filter(|l| !l.trim().is_empty()).collect();
            if !all.contains(&key) {
                all.push(key);
            }
            all.join("\n")
        }
        Some(key) => key.to_owned(),
    };
    secret::store(name, &new).map_err(refuse)?;
    keys(State(app)).await
}

/// What is left of YouTube's allowance for today.
async fn quota(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let guard = QuotaGuard::open(
        &app.home.join("state/quota.json"),
        config.youtube.daily_quota_reserve,
        config.youtube.costs,
    )
    .map_err(refuse)?;
    let now = ac_core::time::Clock::new().now_ts();
    Ok(Json(json!({ "left": guard.remaining(now) })))
}

async fn sign_out(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    auth::logout(&config.youtube.token_profile)
        .await
        .map_err(refuse)?;
    Ok(Json(json!({})))
}

/// Bytes under a folder.
fn weight(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => weight(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

/// Bytes free and in all on the disk a folder is on.
#[cfg(windows)]
fn room(dir: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut all) = (0, 0);
    // SAFETY: a string that ends in 0, and two numbers of ours to write to.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &raw mut free,
            &raw mut all,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some((free, all))
}

#[cfg(not(windows))]
fn room(_dir: &Path) -> Option<(u64, u64)> {
    None
}

async fn disk(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let sessions = app.home.path(&config.paths.sessions);
    let library = app.home.join("library");
    let told = apart(move || {
        let room = room(&sessions);
        Ok(json!({
            "free": room.map(|r| r.0),
            "all": room.map(|r| r.1),
            "sessions": weight(&sessions),
            "library": weight(&library),
        }))
    });
    Ok(Json(told.await?))
}

/// The microphones by the names ffmpeg knows them by, for the live captions.
async fn mics(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let names = apart(move || {
        // It lists them where it says what went wrong, and always ends with an error.
        let said = std::process::Command::new(&config.paths.ffmpeg)
            .args([
                "-hide_banner",
                "-list_devices",
                "true",
                "-f",
                "dshow",
                "-i",
                "dummy",
            ])
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        Ok(audio_devices(&String::from_utf8_lossy(&said.stderr)))
    });
    Ok(Json(json!(names.await?)))
}

/// The names in lines like `[dshow @ 0001] "Microphone (Shure MV7)" (audio)`.
fn audio_devices(said: &str) -> Vec<String> {
    (said.lines())
        .filter_map(|l| l.trim_end().strip_suffix("(audio)")?.split('"').nth(1))
        .map(str::to_owned)
        .collect()
}

/// What `aftercast doctor` finds, and the two programs that are nice to have.
async fn check(State(app): State<Arc<App>>) -> Api {
    let found = apart(move || {
        let mut all: Vec<Value> = doctor::checks(&app.home, &app.config_path)
            .into_iter()
            .map(|c| {
                let how = match c.status {
                    Status::Ok => "ok",
                    Status::Warn => "warn",
                    Status::Fail(_) => "bad",
                };
                json!({ "name": c.name, "how": how, "detail": c.detail })
            })
            .collect();
        let extra = [
            ("claude", super::claude_version()),
            (
                "blender",
                motion_cmd::blender_exe()
                    .ok()
                    .map(|p| p.display().to_string()),
            ),
        ];
        for (name, there) in extra {
            let how = if there.is_some() { "ok" } else { "warn" };
            all.push(json!({ "name": name, "how": how, "detail": there }));
        }
        Ok(all)
    });
    Ok(Json(json!(found.await?)))
}

#[derive(Deserialize)]
struct OpenReq {
    what: String,
}

/// Opens the settings file or a folder of the home in its own program.
async fn open_it(State(app): State<Arc<App>>, Json(req): Json<OpenReq>) -> Api {
    // Without a config that loads this must work most of all: it is how to repair it.
    let config = || Config::load(&app.config_path).unwrap_or_default();
    let path = match req.what.as_str() {
        "file" => app.config_path.clone(),
        "home" => app.home.root().to_path_buf(),
        "sessions" => app.home.path(&config().paths.sessions),
        "logs" => app.home.logs_dir(),
        "addons" => {
            let dir = app.home.join("plugins");
            std::fs::create_dir_all(&dir).map_err(refuse)?;
            dir
        }
        what => return Err(refuse(format!("nothing called {what}"))),
    };
    open::that_detached(path).map_err(refuse)?;
    Ok(Json(json!({})))
}

fn told(p: &plugins::Plugin) -> Value {
    json!({
        "id": p.id, "name": p.name, "text": p.description, "author": p.author,
        "version": p.version, "dock": p.dock,
        "reads": p.caps.reads, "audio": p.caps.audio,
        "network": p.caps.network, "media": p.caps.media,
        "instead": p.overrides_system(),
    })
}

/// The add-ons that are here, and those that cannot be read, with why.
async fn addons(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let list: Vec<Value> = plugins::scan_report(&app.home.join("plugins"))
        .into_iter()
        // The overlays Aftercast comes with have their own page.
        .filter(|(_, found)| !found.as_ref().is_ok_and(plugins::Plugin::is_built_in))
        .map(|(path, found)| match found {
            Ok(p) => {
                let mut one = told(&p);
                one["on"] = json!(config.plugins.get(&p.id).is_none_or(|c| c.enabled));
                one
            }
            Err(e) => json!({ "name": path.file_name().map(|n| n.to_string_lossy()), "bad": e }),
        })
        .collect();
    Ok(Json(json!(list)))
}

#[derive(Deserialize)]
struct FromReq {
    path: PathBuf,
}

/// What an add-on in a folder or a zip asks for. Nothing of it runs.
async fn look(State(app): State<Arc<App>>, Query(req): Query<FromReq>) -> Api {
    let one = apart(move || {
        let found = plugin_cmd::plugin_look(&app.home, &req.path.to_string_lossy())
            .map_err(|e| e.to_string())?;
        let mut one = told(&found);
        let dir = app.home.join("plugins");
        one["here"] = json!(
            plugins::scan(&dir)
                .iter()
                .any(|p| p.id == found.id && !p.is_built_in())
        );
        Ok(one)
    });
    Ok(Json(one.await?))
}

async fn add(State(app): State<Arc<App>>, Json(req): Json<FromReq>) -> Api {
    let all = Arc::clone(&app);
    apart(move || {
        let from = req.path.to_string_lossy();
        plugin_cmd::plugin_add(&all.home, &all.config_path, &from, true, false, false)
            .map_err(|e| e.to_string())
    })
    .await?;
    addons(State(app)).await
}

#[derive(Deserialize)]
struct AddonReq {
    id: String,
    #[serde(default)]
    on: bool,
}

fn known(app: &App, id: &str) -> Result<(), Refused> {
    let there = plugins::scan(&app.home.join("plugins"));
    if there.iter().any(|p| p.id == id && !p.is_built_in()) {
        return Ok(());
    }
    Err(refuse(format!("no add-on {id}")))
}

async fn turn(State(app): State<Arc<App>>, Json(req): Json<AddonReq>) -> Api {
    known(&app, &req.id)?;
    let key = format!("plugins.{}.enabled", req.id);
    config::set_value(&app.config_path, &key, Some(Saved::Bool(req.on))).map_err(refuse)?;
    addons(State(app)).await
}

async fn remove(State(app): State<Arc<App>>, Json(req): Json<AddonReq>) -> Api {
    known(&app, &req.id)?;
    plugin_cmd::plugin_remove(&app.home, &app.config_path, &req.id, true).map_err(refuse)?;
    addons(State(app)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn microphones_are_read_from_ffmpeg() {
        let said = "[dshow @ 1] \"HD Webcam\" (video)\n[dshow @ 1]   Alternative name \"@x\"\n\
            [dshow @ 1] \"Microphone (MV7)\" (audio)\r\n";
        assert_eq!(audio_devices(said), ["Microphone (MV7)"]);
    }

    #[tokio::test]
    async fn settings_commands_and_add_ons_are_changed_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = ac_core::Home::new(dir.path().join("home"));
        home.init().unwrap();
        let path = home.config_file();
        let app = App::new(
            &home,
            &path,
            None,
            Default::default(),
            super::super::Open::default(),
        );
        let put = |key: &str, value: Value| {
            let key = key.to_owned();
            set(State(Arc::clone(&app)), Json(SetReq { key, value }))
        };
        let got = put("record.countdown_s", json!(5)).await.unwrap().0;
        assert_eq!(got["set"]["record.countdown_s"]["value"], 5);
        assert!(put("record.countdown_s", json!(500)).await.is_err());
        assert!(put("overlay.port", json!(1)).await.is_err());
        assert!(put("hotkeys.mark", json!("Ctrl+Nothing")).await.is_err());
        let got = put("hotkeys.mark", json!("Ctrl+Shift+F9")).await.unwrap().0;
        assert_eq!(got["set"]["hotkeys.mark"]["value"], "Ctrl+Shift+F9");
        let got = put("record.countdown_s", Value::Null).await.unwrap().0;
        let one = &got["set"]["record.countdown_s"];
        assert_eq!(one["value"], one["default"]);

        // The commands of a new home are written inline; one is changed, renamed, taken away.
        let say = |was: Option<&str>, name: Option<&str>, text: &str| {
            let own = |t: &str| t.to_owned();
            let (was, name, text) = (was.map(own), name.map(own), own(text));
            command(
                State(Arc::clone(&app)),
                Json(CommandReq { was, name, text }),
            )
        };
        assert!(say(Some("links"), Some("site"), "Here").await.is_ok());
        assert!(say(None, Some("hello"), "Hi").await.is_ok());
        assert!(say(Some("discord"), None, "").await.is_ok());
        assert!(say(None, Some("two words"), "x").await.is_err());
        assert!(say(None, Some("hello"), "again").await.is_err());
        let config = Config::load(&path).unwrap();
        let names: Vec<&str> = config.bot.commands.keys().map(String::as_str).collect();
        assert_eq!(names, ["hello", "site", "support"]);
        assert!(config.bot.commands["site"].reply.is_some());

        let made = dir.path().join("made");
        plugin_cmd::overlay_new(
            "tea-time",
            crate::cli::Template::Plain,
            Some(made.clone()),
            None,
        )
        .unwrap();
        let from = || FromReq { path: made.clone() };
        let seen = look(State(Arc::clone(&app)), Query(from()))
            .await
            .unwrap()
            .0;
        assert_eq!(
            (&seen["id"], &seen["here"]),
            (&json!("tea-time"), &json!(false))
        );
        let list = add(State(Arc::clone(&app)), Json(from())).await.unwrap().0;
        assert_eq!(list[0]["on"], true);
        let one = |on| {
            Json(AddonReq {
                id: "tea-time".into(),
                on,
            })
        };
        let list = turn(State(Arc::clone(&app)), one(false)).await.unwrap().0;
        assert_eq!(list[0]["on"], false);
        let list = remove(State(app), one(false)).await.unwrap().0;
        assert_eq!(list, json!([]));
    }
}
