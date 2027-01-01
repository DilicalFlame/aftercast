//! obs-websocket v5 service (specs/07-obs.md): keeps a connection to OBS, reports scene and
//! output changes as [`Update`]s and performs [`Request`]s. Session logic lives in the
//! controller; this crate only talks to OBS.

mod eye;
mod left;
mod media;
mod once;
mod raw;
mod scenes;

mod delay;
mod folder;

pub use delay::*;
use folder::*;
pub use left::at_rest;
use left::*;

pub use eye::*;
use media::*;
pub use once::*;
use raw::*;
use scenes::*;

use std::time::Duration;

use ac_core::event::OutputState;
use ac_core::obs::{Audio, Item, Media};
use futures_util::StreamExt;
use obws::events::{Event as ObsEvent, OutputState as ObsOutput};
use tokio::sync::mpsc;
use tokio::time::sleep;

const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(4);

/// State read from OBS right after a (re)connect.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub scene: Option<String>,
    pub scenes: Vec<String>,
    pub stream: Output,
    pub record: Output,
    /// Audio inputs and the sources in every scene.
    pub media: Media,
}

/// Status of the stream or record output.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Output {
    pub active: bool,
    pub paused: bool,
    pub reconnecting: bool,
    /// `outputDuration` in seconds.
    pub duration_s: f64,
}

/// Something that happened in OBS (or to the connection).
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    Connected(Snapshot),
    /// Connection failed or was lost; the next attempt is in `retry_in`.
    Down {
        error: String,
        retry_in: Duration,
    },
    Scene(String),
    /// Scenes, inputs or sources were added, removed or renamed: the fresh lists.
    Media(Media),
    /// OBS Virtual Camera started or stopped.
    Camera(bool),
    /// Studio mode went on or off.
    Studio(bool),
    Mute {
        input: String,
        muted: bool,
    },
    Volume {
        input: String,
        db: f64,
    },
    ItemEnabled {
        scene: String,
        id: i64,
        enabled: bool,
    },
    /// A scene has another name, given here or in OBS itself.
    SceneRenamed {
        from: String,
        to: String,
    },
    /// Where an item shows on the canvas (the answer to [`Request::Place`]).
    Place {
        scene: String,
        id: i64,
        /// Left, top, width, height.
        rect: [f32; 4],
        /// The canvas size.
        canvas: (f32, f32),
    },
    /// Which monitor a scene's display capture shows (the answer to [`Request::Screen`]).
    Screen {
        scene: String,
        /// The capture's `monitor_id` (a monitor interface path), when OBS stores one.
        id: Option<String>,
        /// Its `monitor` index.
        index: Option<usize>,
    },
    /// A scene's picture as a `data:image/...;base64,...` address (the answer to [`Request::Shot`]).
    Shot(String),
    /// A source's settings and filters (the answer to [`Request::Source`]).
    Source(ac_core::obs::SourceDetail),
    /// The sources of a scene with their places (the answer to [`Request::Items`]).
    Items(ac_core::obs::SceneDetail),
    /// Audio peaks in dBFS per input (only while meters are on).
    Levels(Vec<(String, f32)>),
    Stats(ac_core::obs::RecStats),
    /// Where OBS records now (after aftercast set it).
    RecordDirectory(String),
    Stream(OutputState),
    Record {
        state: OutputState,
        path: Option<String>,
    },
    /// A [`Request`] failed.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    SetScene(String),
    /// Reloads every Browser source whose URL starts with one of these prefixes. OBS does
    /// not retry a page that failed to load (aftercast was not running yet).
    RefreshBrowsers(Vec<String>),
    /// Stacks the overlay sources (Browser sources whose URL starts with one of `prefixes`)
    /// in every scene: `order` holds overlay names, frontmost first.
    OverlayOrder {
        prefixes: Vec<String>,
        order: Vec<String>,
    },
    /// In the privacy scene (`on`): switch OBS to its Cut transition, remembering the one in
    /// use, so leaving the scene shows no stinger; off: put that one back. Does nothing when
    /// OBS already uses a cut (or has none).
    PrivacyCut {
        on: bool,
    },
    /// Starts OBS Virtual Camera unless it runs (the overlay editor shows it as the picture).
    /// One started this way is stopped again when aftercast lets go of OBS.
    StartVirtualCam,
    /// Stops OBS Virtual Camera if it runs (`:end`).
    StopVirtualCam,
    Mute {
        input: String,
        muted: bool,
    },
    Volume {
        input: String,
        db: f64,
    },
    ItemEnabled {
        scene: String,
        id: i64,
        enabled: bool,
    },
    /// Asks where an item shows on the canvas; answered with [`Update::Place`] (nothing when
    /// OBS refuses, e.g. the item is gone).
    Place {
        scene: String,
        id: i64,
    },
    /// Adds a source to `scene`: a new input, or (kind `scene`) an existing scene by that name.
    AddSource {
        scene: String,
        kind: String,
        name: String,
        settings: serde_json::Value,
    },
    /// A picture of a scene or a source (a small JPEG, or with `clear` a PNG that keeps what is
    /// see-through); answered with [`Update::Shot`].
    Shot {
        scene: String,
        clear: bool,
    },
    /// Reads a source's settings and filters; answered with [`Update::Source`].
    Source {
        name: String,
    },
    /// Changes a source's settings or a filter of it (then the details come again).
    EditSource {
        name: String,
        edit: ac_core::obs::SourceEdit,
    },
    /// Lists the sources of `scene` with their places; answered with [`Update::Items`].
    Items {
        scene: String,
    },
    /// Changes the scenes themselves, or how they come on; answered with [`Update::Media`].
    Scene(ac_core::obs::SceneEdit),
    /// A window with nothing but the picture of a scene or a source, or without one of what
    /// viewers see: it fills that screen, or is a window of its own.
    Project {
        of: Option<String>,
        screen: Option<u32>,
    },
    Studio(bool),
    /// In studio mode: the scene that is got ready. What is in it runs only then.
    Preview(String),
    /// The scene that is edited while another is on and nobody watches: OBS runs what is in it
    /// too, with its studio mode, which is not told as being on. `None`: no longer.
    Ready(Option<String>),
    /// The camera the pointer hides (its scene and item), or none: shown again after a crash.
    Hidden(Option<(String, i64)>),
    /// In studio mode: the scene that is on, again, with what was changed in it since.
    PutAgain,
    /// Another scene collection, or a new one.
    Collection {
        name: String,
        new: bool,
    },
    /// Changes a source of `scene` (then the list comes again).
    EditItem {
        scene: String,
        id: i64,
        edit: ac_core::obs::ItemEdit,
    },
    /// Asks which monitor the display capture in `scene` shows; answered with
    /// [`Update::Screen`] (nothing when the scene has none).
    Screen {
        scene: String,
    },
    /// Puts a Browser source in `scene`: a new input called `source` showing `url` at the
    /// canvas size, or (`existing`) a new item of the input of that name, so every scene
    /// shares one source. `audio` hands its sound to OBS's mixer.
    AddBrowser {
        scene: String,
        source: String,
        url: String,
        existing: bool,
        audio: bool,
    },
    Record(ac_core::command::OutputAction),
    Stream(bool),
    /// Receive audio levels (a high-volume event OBS only sends on request).
    Meters(bool),
    /// Free disk space, dropped frames and the recording's size; answered with
    /// [`Update::Stats`] (nothing when OBS refuses).
    Stats,
    /// Record into this folder from now on, and after every reconnect. The folder OBS had
    /// before is put back when the request channel closes (aftercast exits).
    RecordDirectory(String),
    /// Delay OBS's own sources (cameras, captures, audio) so aftercast's overlays can show
    /// captions ahead of the voice. Undone when aftercast exits.
    Delay(Delay),
}

/// Where OBS listens.
#[derive(Clone)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub password: Option<String>,
}

impl Target {
    /// Parses `ws://host:port` (the scheme is optional; the port defaults to 4455).
    pub fn parse(url: &str, password: Option<String>) -> Result<Self, String> {
        let rest = url
            .strip_prefix("ws://")
            .unwrap_or(url)
            .trim_end_matches('/');
        let (host, port) = match rest.rsplit_once(':') {
            Some((host, port)) => (
                host,
                port.parse()
                    .map_err(|_| format!("bad port in OBS url {url:?}"))?,
            ),
            None => (rest, 4455),
        };
        if host.is_empty() || url.starts_with("wss://") {
            return Err(format!(
                "OBS url must look like ws://127.0.0.1:4455, got {url:?}"
            ));
        }
        Ok(Self {
            host: host.to_owned(),
            port,
            password: password.filter(|p| !p.is_empty()),
        })
    }
}

/// Connects to OBS and reconnects forever with backoff (1 s to 4 s), until the request
/// channel closes. `left` is the file with what has to be put back in OBS.
pub async fn run(
    target: Target,
    left: std::path::PathBuf,
    mut requests: mpsc::UnboundedReceiver<Request>,
    send: impl Fn(Update),
) {
    let mut backoff = BACKOFF_MIN;
    // Survive reconnects: meters stay on if a page still shows them, and the record folder
    // aftercast asked for (with the one OBS had before) is set again.
    let mut meters = false;
    let mut folder = RecordFolder::default();
    let mut delay = Delay::default();
    let (mut kept, mut left) = Kept::open(&left);
    loop {
        let error = match connect(&target).await {
            Ok(client) => {
                backoff = BACKOFF_MIN;
                match serve(
                    &client,
                    &target,
                    &mut requests,
                    &send,
                    &mut meters,
                    &mut folder,
                    &mut delay,
                    &mut kept,
                    &mut left,
                )
                .await
                {
                    Ok(()) => return,
                    Err(e) => e,
                }
            }
            Err(e) => e,
        };
        send(Update::Down {
            error,
            retry_in: backoff,
        });
        let wait = sleep(backoff);
        tokio::pin!(wait);
        loop {
            tokio::select! {
                () = &mut wait => break,
                req = requests.recv() => match req {
                    Some(Request::Meters(on)) => meters = on,
                    Some(Request::RecordDirectory(dir)) => folder.wanted = Some(dir),
                    Some(Request::Delay(d)) => delay = d,
                    Some(_) => send(Update::Failed("OBS is not connected".into())),
                    None => return,
                },
            }
        }
        backoff = (backoff * 2).min(BACKOFF_MAX);
    }
}

/// Connects once and reads the snapshot (`doctor`).
pub async fn probe(target: &Target) -> Result<Snapshot, String> {
    let client = connect(target).await?;
    snapshot(&client, false).await.map_err(|e| error_chain(&e))
}

async fn connect(target: &Target) -> Result<obws::Client, String> {
    obws::Client::connect(&target.host, target.port, target.password.as_deref())
        .await
        .map_err(|e| error_chain(&e))
}

#[allow(clippy::too_many_arguments)]
async fn serve(
    client: &obws::Client,
    target: &Target,
    requests: &mut mpsc::UnboundedReceiver<Request>,
    send: &impl Fn(Update),
    meters: &mut bool,
    folder: &mut RecordFolder,
    delay: &mut Delay,
    kept: &mut Kept,
    left: &mut Left,
) -> Result<(), String> {
    // Subscribe before reading the snapshot so no change falls in between.
    let mut events = client.events().map_err(|e| error_chain(&e))?;
    if *meters {
        subscribe_meters(client, true)
            .await
            .map_err(|e| error_chain(&e))?;
    }
    left.settle(client).await;
    folder.apply(client, left, send).await;
    delay.apply(client, delay.ms, send).await;
    // A delayed scene switch waiting for its time; a newer switch replaces it.
    let mut pending_scene: Option<(tokio::time::Instant, String)> = None;
    // Levels arrive about 20 times a second; pass on at most 10.
    let mut last_levels = tokio::time::Instant::now();
    send(Update::Connected(
        snapshot(client, left.quiet)
            .await
            .map_err(|e| error_chain(&e))?,
    ));
    loop {
        kept.keep(left);
        tokio::select! {
            event = events.next() => match event {
                Some(ObsEvent::ExitStarted) => return Err("OBS is shutting down".into()),
                // OBS answers nothing until the other scenes are there.
                Some(ObsEvent::CurrentSceneCollectionChanging { .. }) => {
                    let there = async {
                        while let Some(event) = events.next().await {
                            if matches!(event, ObsEvent::CurrentSceneCollectionChanged { .. }) {
                                return true;
                            }
                        }
                        false
                    };
                    if !tokio::time::timeout(Duration::from_secs(60), there).await.unwrap_or(false) {
                        return Err("OBS did not finish changing its scene collection".into());
                    }
                    pending_scene = None;
                    left.transition = None;
                    delay.apply(client, delay.ms, send).await;
                    if let Ok(now) = client.scenes().current_program_scene().await {
                        send(Update::Scene(now.id.name));
                    }
                    send(Update::Media(media(client, left.quiet).await.map_err(|e| error_chain(&e))?));
                }
                // Something was added, removed or renamed: list everything again.
                Some(event) if structural(&event) => {
                    if let ObsEvent::SceneNameChanged { old_name, new_name, .. } = &event {
                        send(Update::SceneRenamed { from: old_name.clone(), to: new_name.clone() });
                    }
                    // A new camera or microphone gets the delay too.
                    if matches!(event, ObsEvent::InputCreated { .. }) {
                        delay.apply(client, delay.ms, send).await;
                    }
                    send(Update::Media(media(client, left.quiet).await.map_err(|e| error_chain(&e))?));
                }
                Some(ObsEvent::InputVolumeMeters { inputs }) => {
                    if last_levels.elapsed() >= Duration::from_millis(100) {
                        last_levels = tokio::time::Instant::now();
                        let levels = inputs
                            .into_iter()
                            .map(|i| {
                                let peak = i.levels.iter().map(|c| c[1]).fold(0.0, f32::max);
                                (i.name, ac_core::obs::db(peak))
                            })
                            .collect();
                        send(Update::Levels(levels));
                    }
                }
                Some(ObsEvent::StudioModeStateChanged { enabled }) if left.quiet => left.quiet = enabled,
                Some(event) => if let Some(update) = translate(event) { send(update) },
                None => return Err("connection to OBS lost".into()),
            },
            () = async {
                if let Some((at, _)) = &pending_scene {
                    tokio::time::sleep_until(*at).await;
                }
            }, if pending_scene.is_some() => {
                let (_, name) = pending_scene.take().expect("guarded");
                if let Err(e) = client.scenes().set_current_program_scene(name.as_str()).await {
                    send(Update::Failed(format!("switching to scene {name:?}: {}", error_chain(&e))));
                }
            }
            req = requests.recv() => match req {
                Some(Request::SetScene(name))
                    if delay.ms > 0 && !delay.instant_scenes.contains(&name) =>
                {
                    let at = tokio::time::Instant::now() + Duration::from_millis(delay.ms.into());
                    pending_scene = Some((at, name));
                }
                Some(Request::SetScene(name)) => {
                    pending_scene = None;
                    if let Err(e) = client.scenes().set_current_program_scene(name.as_str()).await {
                        send(Update::Failed(format!("switching to scene {name:?}: {}", error_chain(&e))));
                    }
                }
                Some(Request::PrivacyCut { on }) => {
                    let transitions = client.transitions();
                    if on {
                        if left.transition.is_none()
                            && let (Ok(now), Ok(all)) = (transitions.current().await, transitions.list().await)
                            && now.kind != "cut_transition"
                            && let Some(cut) = all.transitions.iter().find(|t| t.kind == "cut_transition")
                            && transitions.set_current(&cut.id.name).await.is_ok()
                        {
                            left.transition = Some(now.id.name);
                        }
                    } else if let Some(name) = left.transition.take()
                        && let Err(e) = transitions.set_current(&name).await
                    {
                        send(Update::Failed(format!("putting the {name:?} transition back: {}", error_chain(&e))));
                    }
                }
                Some(Request::StartVirtualCam) => {
                    let cam = client.virtual_cam();
                    if !cam.status().await.unwrap_or(false) {
                        match cam.start().await {
                            Ok(()) => left.camera = true,
                            Err(e) => send(Update::Failed(format!("starting the virtual camera: {}", error_chain(&e)))),
                        }
                    }
                }
                Some(Request::StopVirtualCam) => {
                    let cam = client.virtual_cam();
                    if cam.status().await.unwrap_or(false)
                        && let Err(e) = cam.stop().await
                    {
                        send(Update::Failed(format!("stopping the virtual camera: {}", error_chain(&e))));
                    }
                }
                Some(Request::Mute { input, muted }) => {
                    if let Err(e) = client.inputs().set_muted(input.as_str().into(), muted).await {
                        send(Update::Failed(format!("muting {input:?}: {}", error_chain(&e))));
                    }
                }
                Some(Request::Volume { input, db }) => {
                    let volume = obws::requests::inputs::Volume::Db(db as f32);
                    if let Err(e) = client.inputs().set_volume(input.as_str().into(), volume).await {
                        send(Update::Failed(format!("volume of {input:?}: {}", error_chain(&e))));
                    }
                }
                Some(Request::ItemEnabled { scene, id, enabled }) => {
                    let set = obws::requests::scene_items::SetEnabled {
                        scene: scene.as_str().into(),
                        item_id: id,
                        enabled,
                    };
                    if let Err(e) = client.scene_items().set_enabled(set).await {
                        send(Update::Failed(format!("showing a source in {scene:?}: {}", error_chain(&e))));
                    }
                    // Hidden or shown for the viewers, now: studio mode would keep it waiting.
                    let now = client.scenes().current_program_scene().await;
                    if now.is_ok_and(|now| now.id.name == scene)
                        && client.ui().studio_mode_enabled().await.unwrap_or(false)
                        && let Err(e) = put_again(client, true).await
                    {
                        send(Update::Failed(format!("putting the scene on: {}", error_chain(&e))));
                    }
                }
                Some(Request::Hidden(camera)) => left.hidden = camera,
                Some(Request::AddSource { scene, kind, name, settings }) => {
                    let done = if kind == "scene" {
                        let item = obws::requests::scene_items::CreateSceneItem {
                            scene: scene.as_str().into(),
                            source: name.as_str().into(),
                            enabled: Some(true),
                        };
                        client.scene_items().create(item).await.map(|_| ())
                    } else {
                        let create = obws::requests::inputs::Create {
                            scene: scene.as_str().into(),
                            input: name.as_str(),
                            kind: kind.as_str(),
                            settings: Some(settings),
                            enabled: Some(true),
                        };
                        client.inputs().create(create).await.map(|_| ())
                    };
                    if let Err(e) = done {
                        send(Update::Failed(format!("adding {name:?} to {scene:?}: {}", error_chain(&e))));
                    }
                    if let Ok(d) = scene_detail(client, &scene).await {
                        send(Update::Items(d));
                    }
                }
                Some(Request::Shot { scene, clear }) => {
                    let shot = obws::requests::sources::TakeScreenshot {
                        source: scene.as_str().into(),
                        format: if clear { "png" } else { "jpg" },
                        width: Some(960),
                        height: None,
                        compression_quality: (!clear).then_some(55),
                    };
                    if let Ok(image) = client.sources().take_screenshot(shot).await {
                        send(Update::Shot(image));
                    }
                }
                Some(Request::Source { name }) => {
                    send(Update::Source(source_detail(client, &name).await));
                }
                Some(Request::EditSource { name, edit }) => {
                    if let Err(e) = edit_source(client, &name, &edit).await {
                        send(Update::Failed(format!("editing {name:?}: {}", error_chain(&e))));
                    }
                    send(Update::Source(source_detail(client, &name).await));
                }
                Some(Request::Items { scene }) => match scene_detail(client, &scene).await {
                    Ok(d) => send(Update::Items(d)),
                    Err(e) => send(Update::Failed(format!("listing {scene:?}: {}", error_chain(&e)))),
                },
                Some(Request::Studio(on)) => {
                    if let Err(e) = client.ui().set_studio_mode_enabled(on).await {
                        send(Update::Failed(format!("studio mode: {}", error_chain(&e))));
                    } else if std::mem::take(&mut left.quiet) {
                        // It was on already: OBS has nothing to tell.
                        send(Update::Studio(on));
                    }
                }
                Some(Request::Project { of, screen }) => {
                    if let Err(e) = project(client, of.as_deref(), screen).await {
                        send(Update::Failed(format!("opening the picture: {}", error_chain(&e))));
                    }
                }
                Some(Request::Preview(scene)) => {
                    // Asked again and again while it is edited: one that is gone is no news.
                    if let Err(e) = client.scenes().set_current_preview_scene(scene.as_str()).await {
                        tracing::debug!("getting {scene:?} ready: {}", error_chain(&e));
                    }
                }
                Some(Request::Ready(scene)) => {
                    if let Err(e) = get_ready(client, scene.as_deref(), &mut left.quiet).await {
                        tracing::debug!("getting {scene:?} ready: {}", error_chain(&e));
                    }
                }
                Some(Request::PutAgain) => {
                    if let Err(e) = put_again(client, false).await {
                        send(Update::Failed(format!("putting the scene on: {}", error_chain(&e))));
                    }
                }
                Some(Request::Collection { name, new }) => {
                    if let Err(e) = collection(client, &name, new).await {
                        send(Update::Failed(format!("the scene collection {name:?}: {e}")));
                    }
                }
                Some(Request::Scene(edit)) => {
                    if let Err(e) = scene_edit(client, target, &edit).await {
                        send(Update::Failed(e));
                    }
                    send(Update::Media(media(client, left.quiet).await.map_err(|e| error_chain(&e))?));
                }
                Some(Request::EditItem { scene, id, edit }) => {
                    if let Err(e) = edit_item(client, &scene, id, &edit).await {
                        send(Update::Failed(format!("editing a source in {scene:?}: {}", error_chain(&e))));
                    }
                    let scene = edit.to.unwrap_or(scene);
                    if let Ok(d) = scene_detail(client, &scene).await {
                        send(Update::Items(d));
                    }
                }
                Some(Request::Place { scene, id }) => {
                    let t = client.scene_items().transform(scene.as_str().into(), id).await;
                    let v = client.config().video_settings().await;
                    if let (Err(e), _) | (_, Err(e)) = (&t, &v) {
                        // Once per failure streak: the controller asks every second.
                        if !PLACE_FAILING.swap(true, std::sync::atomic::Ordering::Relaxed) {
                            tracing::warn!("facecam: OBS would not tell where {id} in {scene:?} is: {}", error_chain(e));
                        }
                    }
                    if let (Ok(t), Ok(v)) = (t, v) {
                        PLACE_FAILING.store(false, std::sync::atomic::Ordering::Relaxed);
                        let size = if t.bounds_type == obws::common::BoundsType::None {
                            (
                                (t.source_width - (t.crop_left + t.crop_right) as f32) * t.scale_x,
                                (t.source_height - (t.crop_top + t.crop_bottom) as f32) * t.scale_y,
                            )
                        } else {
                            (t.bounds_width, t.bounds_height)
                        };
                        let rect = ac_core::obs::placed(
                            (t.position_x, t.position_y),
                            size,
                            u8::from(t.alignment),
                        );
                        send(Update::Place {
                            scene,
                            id,
                            rect,
                            canvas: (v.base_width as f32, v.base_height as f32),
                        });
                    }
                }
                Some(Request::Screen { scene }) => {
                    let Ok(items) = client.scene_items().list(scene.as_str().into()).await else {
                        continue;
                    };
                    for item in items {
                        let name = item.source_name.as_str();
                        let Ok(got) = client
                            .inputs()
                            .settings::<serde_json::Value>(name.into())
                            .await
                        else {
                            continue;
                        };
                        if got.kind != "monitor_capture" {
                            continue;
                        }
                        let id = got.settings["monitor_id"].as_str().map(str::to_owned);
                        let index = got.settings["monitor"].as_u64().map(|i| i as usize);
                        send(Update::Screen { scene, id, index });
                        break;
                    }
                }
                Some(Request::AddBrowser { scene, source, url, existing, audio }) => {
                    let done = if existing {
                        let item = obws::requests::scene_items::CreateSceneItem {
                            scene: scene.as_str().into(),
                            source: source.as_str().into(),
                            enabled: Some(true),
                        };
                        client.scene_items().create(item).await.map(|_| ())
                    } else {
                        let (w, h) = client
                            .config()
                            .video_settings()
                            .await
                            .map_or((1920, 1080), |v| (v.base_width, v.base_height));
                        let create = obws::requests::inputs::Create {
                            scene: scene.as_str().into(),
                            input: source.as_str(),
                            kind: "browser_source",
                            settings: Some(serde_json::json!({
                                "url": url, "width": w, "height": h, "reroute_audio": audio
                            })),
                            enabled: Some(true),
                        };
                        client.inputs().create(create).await.map(|_| ())
                    };
                    if let Err(e) = done {
                        send(Update::Failed(format!("adding {source:?} to {scene:?}: {}", error_chain(&e))));
                    }
                }
                Some(Request::RecordDirectory(dir)) => {
                    folder.wanted = Some(dir);
                    folder.apply(client, left, send).await;
                }
                Some(Request::Delay(d)) => {
                    *delay = d;
                    delay.apply(client, delay.ms, send).await;
                }
                Some(Request::Meters(on)) => {
                    *meters = on;
                    if let Err(e) = subscribe_meters(client, on).await {
                        send(Update::Failed(format!("audio meters: {}", error_chain(&e))));
                    }
                }
                Some(Request::Stats) => {
                    if let Ok(s) = client.general().stats().await {
                        let bytes = client.recording().status().await.map_or(0, |r| r.bytes);
                        send(Update::Stats(ac_core::obs::RecStats {
                            disk_mb: s.available_disk_space,
                            dropped: s.render_skipped_frames + s.output_skipped_frames,
                            frames: s.render_total_frames + s.output_total_frames,
                            bytes,
                        }));
                    }
                }
                Some(Request::Record(action)) => {
                    use ac_core::command::OutputAction as A;
                    let rec = client.recording();
                    let result = match action {
                        A::Start => rec.start().await,
                        A::Stop => rec.stop().await.map(|_| ()),
                        A::Pause => rec.pause().await,
                        A::Resume => rec.resume().await,
                    };
                    if let Err(e) = result {
                        send(Update::Failed(format!("recording: {}", error_chain(&e))));
                    }
                }
                Some(Request::Stream(on)) => {
                    let result = if on {
                        client.streaming().start().await
                    } else {
                        client.streaming().stop().await
                    };
                    if let Err(e) = result {
                        send(Update::Failed(format!("streaming: {}", error_chain(&e))));
                    }
                }
                Some(Request::OverlayOrder { prefixes, order }) => {
                    if let Err(e) = overlay_order(client, &prefixes, &order).await {
                        send(Update::Failed(format!("stacking overlays: {}", error_chain(&e))));
                    }
                }
                Some(Request::RefreshBrowsers(prefixes)) => {
                    if let Err(e) = refresh_browsers(client, &prefixes).await {
                        send(Update::Failed(format!("refreshing overlays: {}", error_chain(&e))));
                    }
                }
                // aftercast is exiting: OBS is as it was before.
                None => {
                    left.put_back(client).await;
                    kept.keep(left);
                    delay.apply(client, 0, send).await;
                    return Ok(());
                }
            },
        }
    }
}

async fn refresh_browsers(client: &obws::Client, prefixes: &[String]) -> obws::error::Result<()> {
    #[derive(serde::Deserialize)]
    struct Browser {
        url: Option<String>,
    }
    for input in client.inputs().list(Some("browser_source")).await? {
        let name = input.id.name.as_str();
        let url = client
            .inputs()
            .settings::<Browser>(name.into())
            .await?
            .settings
            .url;
        if url.is_some_and(|u| prefixes.iter().any(|p| u.starts_with(p.as_str()))) {
            client
                .inputs()
                .press_properties_button(name.into(), "refreshnocache")
                .await?;
        }
    }
    Ok(())
}

/// Events after which the lists of scenes, inputs and sources must be read again.
fn structural(event: &ObsEvent) -> bool {
    matches!(
        event,
        ObsEvent::InputCreated { .. }
            | ObsEvent::InputRemoved { .. }
            | ObsEvent::InputNameChanged { .. }
            | ObsEvent::SceneItemCreated { .. }
            | ObsEvent::SceneItemRemoved { .. }
            | ObsEvent::SceneCreated { .. }
            | ObsEvent::SceneRemoved { .. }
            | ObsEvent::SceneNameChanged { .. }
            | ObsEvent::SceneListChanged { .. }
            | ObsEvent::SceneCollectionListChanged { .. }
            | ObsEvent::CurrentSceneTransitionChanged { .. }
            | ObsEvent::CurrentSceneTransitionDurationChanged { .. }
    )
}

async fn snapshot(client: &obws::Client, quiet: bool) -> obws::error::Result<Snapshot> {
    let media = media(client, quiet).await?;
    let stream = client.streaming().status().await?;
    let record = client.recording().status().await?;
    Ok(Snapshot {
        scene: Some(client.scenes().current_program_scene().await?.id.name),
        scenes: media.scenes.clone(),
        media,
        stream: Output {
            active: stream.active,
            paused: false,
            reconnecting: stream.reconnecting,
            duration_s: stream.duration.as_seconds_f64(),
        },
        record: Output {
            active: record.active,
            paused: record.paused,
            reconnecting: false,
            duration_s: record.duration.as_seconds_f64(),
        },
    })
}

fn translate(event: ObsEvent) -> Option<Update> {
    Some(match event {
        ObsEvent::CurrentProgramSceneChanged { id } => Update::Scene(id.name),
        ObsEvent::InputMuteStateChanged { id, muted } => Update::Mute {
            input: id.name,
            muted,
        },
        ObsEvent::InputVolumeChanged { id, db, .. } => Update::Volume { input: id.name, db },
        ObsEvent::SceneItemEnableStateChanged {
            scene,
            item_id,
            enabled,
        } => Update::ItemEnabled {
            scene: scene.name,
            id: item_id as i64,
            enabled,
        },
        ObsEvent::StudioModeStateChanged { enabled } => Update::Studio(enabled),
        ObsEvent::VirtualcamStateChanged { active, .. } => Update::Camera(active),
        ObsEvent::StreamStateChanged { state, .. } => Update::Stream(output_state(state)?),
        ObsEvent::RecordStateChanged { state, path, .. } => Update::Record {
            state: output_state(state)?,
            path,
        },
        ObsEvent::RecordFileChanged { path } => Update::Record {
            state: OutputState::FileChanged,
            path: Some(path),
        },
        _ => return None,
    })
}

/// Final output states only; `starting`/`stopping` are transitions.
fn output_state(state: ObsOutput) -> Option<OutputState> {
    Some(match state {
        ObsOutput::Started | ObsOutput::Reconnected => OutputState::Started,
        ObsOutput::Stopped => OutputState::Stopped,
        ObsOutput::Reconnecting => OutputState::Reconnecting,
        ObsOutput::Paused => OutputState::Paused,
        ObsOutput::Resumed => OutputState::Resumed,
        _ => return None,
    })
}

fn error_chain(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        // Some errors already include their source in their message.
        let s_text = s.to_string();
        if !text.contains(&s_text) {
            text = format!("{text}: {s_text}");
        }
        source = s.source();
    }
    text
}

#[cfg(test)]
mod tests;
