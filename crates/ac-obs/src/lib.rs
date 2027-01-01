//! obs-websocket v5 service (specs/07-obs.md): keeps a connection to OBS, reports scene and
//! output changes as [`Update`]s and performs [`Request`]s. Session logic lives in the
//! controller; this crate only talks to OBS.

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
    Studio(bool),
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

/// `[stream] delay_ms` as OBS applies it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Delay {
    /// 0 to 500 (OBS's Render Delay filter stops at 500 ms).
    pub ms: u32,
    /// Browser sources with these URL prefixes (aftercast's overlays) stay on time.
    pub overlays: Vec<String>,
    /// Scenes switched to at once (privacy); every other switch waits `ms`, so the delayed
    /// picture never shows what was on screen before it.
    pub instant_scenes: Vec<String>,
    /// The audio sync offset aftercast added per input, so a crash is undone next run.
    pub ledger: std::path::PathBuf,
}

/// Whether the last facecam place request failed (so a failure is logged once).
static PLACE_FAILING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Name of the Render Delay filter aftercast adds to video sources.
const DELAY_FILTER: &str = "aftercast delay";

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
/// channel closes.
pub async fn run(
    target: Target,
    mut requests: mpsc::UnboundedReceiver<Request>,
    send: impl Fn(Update),
) {
    let mut backoff = BACKOFF_MIN;
    // Survive reconnects: meters stay on if a page still shows them, and the record folder
    // aftercast asked for (with the one OBS had before) is set again.
    let mut meters = false;
    let mut folder = RecordFolder::default();
    let mut delay = Delay::default();
    let mut camera = false;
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
                    &mut camera,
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
    snapshot(&client).await.map_err(|e| error_chain(&e))
}

async fn connect(target: &Target) -> Result<obws::Client, String> {
    obws::Client::connect(&target.host, target.port, target.password.as_deref())
        .await
        .map_err(|e| error_chain(&e))
}

/// Reports the snapshot, then forwards events and performs requests until the connection
/// drops (`Err`) or the request channel closes (`Ok`).
/// The record folder aftercast wants, and the one OBS had before (to put back).
#[derive(Default)]
struct RecordFolder {
    wanted: Option<String>,
    original: Option<String>,
    /// The recording format OBS had (its settings category and value), put back at the end.
    format: Option<(&'static str, String)>,
}

impl RecordFolder {
    /// Points OBS at the wanted folder, remembering OBS's own the first time.
    async fn apply(&mut self, client: &obws::Client, send: &impl Fn(Update)) {
        let Some(dir) = self.wanted.clone() else {
            return;
        };
        if self.original.is_none() {
            match client.config().record_directory().await {
                Ok(original) => self.original = Some(original),
                Err(e) => {
                    send(Update::Failed(format!(
                        "reading the record folder: {}",
                        error_chain(&e)
                    )));
                    return;
                }
            }
        }
        self.fragment(client).await;
        match client.config().set_record_directory(&dir).await {
            Ok(()) => send(Update::RecordDirectory(dir)),
            Err(e) => send(Update::Failed(format!(
                "recording into {dir}: {} (needs OBS 30.2 or newer)",
                error_chain(&e)
            ))),
        }
    }

    /// Records fragmented mp4: the file plays while it grows, so the app's player can
    /// go back in it. Takes effect with the next recording.
    async fn fragment(&mut self, client: &obws::Client) {
        if self.format.is_some() {
            return;
        }
        let profiles = client.profiles();
        let advanced = profiles
            .parameter("Output", "Mode")
            .await
            .ok()
            .and_then(|p| p.value)
            .is_some_and(|m| m == "Advanced");
        let category = if advanced { "AdvOut" } else { "SimpleOutput" };
        let Some(current) = profiles
            .parameter(category, "RecFormat2")
            .await
            .ok()
            .and_then(|p| p.value)
        else {
            return;
        };
        if current != "fragmented_mp4" {
            let set = obws::requests::profiles::SetParameter {
                category,
                name: "RecFormat2",
                value: Some("fragmented_mp4"),
            };
            if profiles.set_parameter(set).await.is_ok() {
                self.format = Some((category, current));
            }
        }
    }

    /// Puts OBS's own folder (and recording format) back.
    async fn restore(&mut self, client: &obws::Client) {
        if let Some((category, value)) = self.format.take() {
            let set = obws::requests::profiles::SetParameter {
                category,
                name: "RecFormat2",
                value: Some(&value),
            };
            let _ = client.profiles().set_parameter(set).await;
        }
        if let Some(original) = self.original.take() {
            let _ = client.config().set_record_directory(&original).await;
        }
    }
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
    // Whether the Virtual Camera that runs was started by aftercast.
    camera: &mut bool,
) -> Result<(), String> {
    // Subscribe before reading the snapshot so no change falls in between.
    let mut events = client.events().map_err(|e| error_chain(&e))?;
    if *meters {
        subscribe_meters(client, true)
            .await
            .map_err(|e| error_chain(&e))?;
    }
    folder.apply(client, send).await;
    delay.apply(client, delay.ms, send).await;
    // A delayed scene switch waiting for its time; a newer switch replaces it.
    let mut pending_scene: Option<(tokio::time::Instant, String)> = None;
    // The transition OBS used before `Request::PrivacyCut` switched it to a cut.
    let mut saved_transition: Option<String> = None;
    // Levels arrive about 20 times a second; pass on at most 10.
    let mut last_levels = tokio::time::Instant::now();
    send(Update::Connected(
        snapshot(client).await.map_err(|e| error_chain(&e))?,
    ));
    loop {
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
                    saved_transition = None;
                    delay.apply(client, delay.ms, send).await;
                    if let Ok(now) = client.scenes().current_program_scene().await {
                        send(Update::Scene(now.id.name));
                    }
                    send(Update::Media(media(client).await.map_err(|e| error_chain(&e))?));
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
                    send(Update::Media(media(client).await.map_err(|e| error_chain(&e))?));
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
                        if saved_transition.is_none()
                            && let (Ok(now), Ok(all)) = (transitions.current().await, transitions.list().await)
                            && now.kind != "cut_transition"
                            && let Some(cut) = all.transitions.iter().find(|t| t.kind == "cut_transition")
                            && transitions.set_current(&cut.id.name).await.is_ok()
                        {
                            saved_transition = Some(now.id.name);
                        }
                    } else if let Some(name) = saved_transition.take()
                        && let Err(e) = transitions.set_current(&name).await
                    {
                        send(Update::Failed(format!("putting the {name:?} transition back: {}", error_chain(&e))));
                    }
                }
                Some(Request::StartVirtualCam) => {
                    let cam = client.virtual_cam();
                    if !cam.status().await.unwrap_or(false) {
                        match cam.start().await {
                            Ok(()) => *camera = true,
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
                    send(Update::Media(media(client).await.map_err(|e| error_chain(&e))?));
                }
                Some(Request::EditItem { scene, id, edit }) => {
                    if let Err(e) = edit_item(client, &scene, id, &edit).await {
                        send(Update::Failed(format!("editing a source in {scene:?}: {}", error_chain(&e))));
                    }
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
                    folder.apply(client, send).await;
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
                // aftercast is exiting: give OBS its own record folder back.
                None => {
                    folder.restore(client).await;
                    if *camera {
                        let _ = client.virtual_cam().stop().await;
                    }
                    delay.apply(client, 0, send).await;
                    return Ok(());
                }
            },
        }
    }
}

impl Delay {
    /// Sets every source's delay to `ms` (0 removes it): a Render Delay filter on video
    /// sources, the audio sync offset on audio ones, minus what aftercast added before.
    async fn apply(&self, client: &obws::Client, ms: u32, send: &impl Fn(Update)) {
        if self.ledger.as_os_str().is_empty() {
            return; // never asked for
        }
        if let Err(e) = self.try_apply(client, ms.min(500)).await {
            send(Update::Failed(format!("stream delay: {}", error_chain(&e))));
        }
    }

    async fn try_apply(&self, client: &obws::Client, ms: u32) -> obws::error::Result<()> {
        let mut added: std::collections::BTreeMap<String, i64> =
            std::fs::read_to_string(&self.ledger)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let want = i64::from(ms);
        for input in client.inputs().list(None).await? {
            let name = input.id.name.as_str();
            if input.kind == "browser_source" && self.is_overlay(client, name).await {
                continue;
            }
            // Inputs without audio refuse this.
            if let Ok(offset) = client.inputs().audio_sync_offset(name.into()).await {
                let had = added.get(name).copied().unwrap_or(0);
                if had != want {
                    let base = offset.whole_milliseconds() as i64 - had;
                    let to = time::Duration::milliseconds(base + want);
                    client
                        .inputs()
                        .set_audio_sync_offset(name.into(), to)
                        .await?;
                    if want == 0 {
                        added.remove(name);
                    } else {
                        added.insert(name.to_owned(), want);
                    }
                    let json = serde_json::to_string(&added).unwrap_or_default();
                    let _ = std::fs::write(&self.ledger, json);
                }
            }
            if !has_live_video(&input.kind) {
                continue;
            }
            let filters = client.filters();
            let settings = serde_json::json!({ "delay_ms": ms });
            match filters.get(name.into(), DELAY_FILTER).await.ok() {
                Some(_) if ms == 0 => filters.remove(name.into(), DELAY_FILTER).await?,
                Some(f) if f.settings.get("delay_ms") != Some(&settings["delay_ms"]) => {
                    filters
                        .set_settings(obws::requests::filters::SetSettings {
                            source: name.into(),
                            filter: DELAY_FILTER,
                            settings,
                            overlay: Some(true),
                        })
                        .await?;
                }
                None if ms > 0 => {
                    filters
                        .create(obws::requests::filters::Create {
                            source: name.into(),
                            filter: DELAY_FILTER,
                            kind: "gpu_delay",
                            settings: Some(settings),
                        })
                        .await?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    async fn is_overlay(&self, client: &obws::Client, name: &str) -> bool {
        #[derive(serde::Deserialize)]
        struct Browser {
            url: Option<String>,
        }
        client
            .inputs()
            .settings::<Browser>(name.into())
            .await
            .ok()
            .and_then(|s| s.settings.url)
            .is_some_and(|u| self.overlays.iter().any(|p| u.starts_with(p.as_str())))
    }
}

/// Sources whose picture moves on its own (cameras, captures, media, other pages) get the
/// Render Delay filter. Audio-only and still sources (images, colors, text) do not: each
/// filter holds up to 500 ms of frames in video memory.
fn has_live_video(kind: &str) -> bool {
    const STILL_OR_AUDIO: [&str; 10] = [
        "wasapi",
        "coreaudio",
        "pulse",
        "alsa",
        "jack",
        "sck_audio",
        "image_source",
        "color_source",
        "text_",
        "slideshow",
    ];
    !STILL_OR_AUDIO.iter().any(|p| kind.starts_with(p))
}

/// A source's settings, filters and the lists its settings pick from. What OBS will not say
/// (a scene has no settings) stays empty.
async fn source_detail(client: &obws::Client, name: &str) -> ac_core::obs::SourceDetail {
    use serde_json::Value;
    let mut out = ac_core::obs::SourceDetail {
        source: name.to_owned(),
        ..Default::default()
    };
    if let Ok(s) = client.inputs().settings::<Value>(name.into()).await {
        out.kind = s.kind.clone();
        out.settings = s.settings;
        out.defaults = client
            .inputs()
            .default_settings::<Value>(&s.kind)
            .await
            .unwrap_or_default();
        // Settings that pick from a list: the camera, the monitor, the window, the audio device.
        for prop in [
            "video_device_id",
            "device_id",
            "monitor_id",
            "monitor",
            "window",
        ] {
            if let Ok(list) = client
                .inputs()
                .properties_list_property_items(name.into(), prop)
                .await
            {
                let items = list
                    .into_iter()
                    .filter(|i| i.enabled)
                    .map(|i| (i.name, i.value))
                    .collect();
                out.choices.insert(prop.to_owned(), items);
            }
        }
    }
    if let Ok(list) = client.filters().list(name.into()).await {
        for f in list {
            let defaults = client
                .filters()
                .default_settings::<Value>(&f.kind)
                .await
                .unwrap_or_default();
            out.filters.push(ac_core::obs::FilterDetail {
                name: f.name,
                kind: f.kind,
                enabled: f.enabled,
                index: f.index,
                settings: f.settings,
                defaults,
            });
        }
    }
    out.filter_kinds = client.filters().list_kinds().await.unwrap_or_default();
    out
}

/// Applies an editor change to a source or one of its filters.
async fn edit_source(
    client: &obws::Client,
    name: &str,
    e: &ac_core::obs::SourceEdit,
) -> obws::error::Result<()> {
    use obws::requests::filters as f;
    use serde_json::Value;
    if let Some(settings) = &e.settings {
        let set = obws::requests::inputs::SetSettings {
            input: name.into(),
            settings,
            overlay: Some(true),
        };
        client.inputs().set_settings(set).await?;
    }
    let filters = client.filters();
    if let Some(kind) = &e.add_filter {
        let create = f::Create::<Value> {
            source: name.into(),
            filter: &e.filter,
            kind,
            settings: None,
        };
        return filters.create(create).await;
    }
    if e.filter.is_empty() {
        return Ok(());
    }
    if e.filter_remove {
        return filters.remove(name.into(), &e.filter).await;
    }
    if let Some(enabled) = e.filter_enabled {
        filters
            .set_enabled(f::SetEnabled {
                source: name.into(),
                filter: &e.filter,
                enabled,
            })
            .await?;
    }
    if let Some(index) = e.filter_index {
        filters
            .set_index(f::SetIndex {
                source: name.into(),
                filter: &e.filter,
                index,
            })
            .await?;
    }
    if let Some(settings) = &e.filter_settings {
        let set = f::SetSettings {
            source: name.into(),
            filter: &e.filter,
            settings,
            overlay: Some(true),
        };
        filters.set_settings(set).await?;
    }
    if let Some(new_name) = &e.filter_rename {
        filters
            .set_name(f::SetName {
                source: name.into(),
                filter: &e.filter,
                new_name,
            })
            .await?;
    }
    Ok(())
}

/// The sources of a scene with their places on OBS's canvas.
async fn scene_detail(
    client: &obws::Client,
    scene: &str,
) -> obws::error::Result<ac_core::obs::SceneDetail> {
    // One round trip for all of it: the requests share the connection, and this is asked every
    // second and after each edit, ahead of whatever the editor sends next (an eye toggle).
    let items = client.scene_items();
    let inputs = client.inputs();
    let config = client.config();
    let (video, list, kinds) = futures_util::future::join3(
        config.video_settings(),
        items.list(scene.into()),
        inputs.list_kinds(false),
    )
    .await;
    let video = video?;
    let rows = futures_util::future::try_join_all(list?.into_iter().map(|it| async {
        let (t, enabled, locked, blend) = futures_util::future::try_join4(
            items.transform(scene.into(), it.id),
            items.enabled(scene.into(), it.id),
            items.locked(scene.into(), it.id),
            items.blend_mode(scene.into(), it.id),
        )
        .await?;
        Ok::<_, obws::error::Error>((it, t, enabled, locked, blend))
    }))
    .await?;
    let mut out = Vec::new();
    for (it, t, enabled, locked, blend) in rows {
        let kind = match (it.is_group, it.input_kind) {
            (Some(true), _) => "group".to_owned(),
            (_, Some(kind)) => kind,
            _ => "scene".to_owned(),
        };
        out.push(ac_core::obs::ItemDetail {
            id: it.id,
            source: it.source_name,
            kind,
            enabled,
            locked,
            index: it.index,
            x: t.position_x,
            y: t.position_y,
            width: t.width,
            height: t.height,
            scale_x: t.scale_x,
            scale_y: t.scale_y,
            rotation: t.rotation,
            source_w: t.source_width,
            source_h: t.source_height,
            alignment: u8::from(t.alignment),
            bounds: t.bounds_type != obws::common::BoundsType::None,
            bounds_w: t.bounds_width,
            bounds_h: t.bounds_height,
            crop: [t.crop_left, t.crop_right, t.crop_top, t.crop_bottom],
            blend: blend_name(blend),
        });
    }
    Ok(ac_core::obs::SceneDetail {
        scene: scene.to_owned(),
        canvas: [video.base_width as f32, video.base_height as f32],
        items: out,
        input_kinds: kinds.unwrap_or_default(),
    })
}

/// OBS's `OBS_BLEND_NORMAL` is our `normal`.
fn blend_name(mode: obws::common::BlendMode) -> String {
    let name = serde_json::to_value(mode).unwrap_or_default();
    let name = name.as_str().unwrap_or("OBS_BLEND_NORMAL");
    name.trim_start_matches("OBS_BLEND_").to_lowercase()
}

fn blend_mode(name: &str) -> Option<obws::common::BlendMode> {
    serde_json::from_value(format!("OBS_BLEND_{}", name.to_uppercase()).into()).ok()
}

/// Changes the scenes, or how they come on.
async fn scene_edit(
    client: &obws::Client,
    target: &Target,
    edit: &ac_core::obs::SceneEdit,
) -> Result<(), String> {
    use ac_core::obs::SceneEdit as E;
    let scenes = client.scenes();
    let millis = |ms: &u32| time::Duration::milliseconds((*ms).clamp(50, 20_000).into());
    let (what, done) = match edit {
        E::New { name } => ("making", scenes.create(name).await.map(|_| ())),
        E::Copy { scene, name } => ("copying", copy_scene(client, scene, name).await),
        E::Rename { scene, name } => (
            "renaming",
            scenes.set_name(scene.as_str().into(), name).await,
        ),
        E::Remove { scene, .. } => ("deleting", scenes.remove(scene.as_str().into()).await),
        E::Transition {
            scene: Some(scene),
            name: None,
            ..
        } => {
            return clear_transition(target, scene)
                .await
                .map_err(|e| format!("the transition of {scene:?}: {e}"));
        }
        E::Transition {
            scene: Some(scene),
            name: Some(name),
            ms,
        } => {
            let set = obws::requests::scenes::SetTransitionOverride {
                scene: scene.as_str().into(),
                transition: Some(name),
                duration: ms.as_ref().map(millis),
            };
            (
                "the transition of",
                scenes.set_transition_override(set).await,
            )
        }
        E::Transition {
            scene: None,
            name,
            ms,
        } => {
            let transitions = client.transitions();
            let mut done = Ok(());
            if let Some(name) = name {
                done = transitions.set_current(name).await;
            }
            if let (Ok(()), Some(ms)) = (&done, ms) {
                done = transitions.set_current_duration(millis(ms)).await;
            }
            ("the transition of", done)
        }
    };
    let of = match edit {
        E::New { name } => name,
        E::Copy { scene, .. } | E::Rename { scene, .. } | E::Remove { scene, .. } => scene,
        E::Transition { scene, .. } => scene.as_deref().unwrap_or("every scene"),
    };
    done.map_err(|e| format!("{what} {of:?}: {}", error_chain(&e)))
}

/// A new scene with everything `scene` has: the same sources in the same places, its filters
/// and its transition. One that cannot be finished is taken away again.
async fn copy_scene(client: &obws::Client, scene: &str, name: &str) -> obws::error::Result<()> {
    client.scenes().create(name).await?;
    let done = fill_scene(client, scene, name).await;
    if done.is_err() {
        let _ = client.scenes().remove(name.into()).await;
    }
    done
}

async fn fill_scene(client: &obws::Client, from: &str, to: &str) -> obws::error::Result<()> {
    use obws::requests::{filters, scene_items as r, scenes};
    let items = client.scene_items();
    let mut list = items.list(from.into()).await?;
    list.sort_by_key(|i| i.index); // each new one lands in front
    for item in list {
        let blend = items.blend_mode(from.into(), item.id).await?;
        let locked = items.locked(from.into(), item.id).await?;
        let dup = r::Duplicate {
            scene: from.into(),
            item_id: item.id,
            destination: Some(to.into()),
        };
        let item_id = items.duplicate(dup).await?;
        items
            .set_blend_mode(r::SetBlendMode {
                scene: to.into(),
                item_id,
                mode: blend,
            })
            .await?;
        if locked {
            let set = r::SetLocked {
                scene: to.into(),
                item_id,
                locked,
            };
            items.set_locked(set).await?;
        }
    }
    for f in client.filters().list(from.into()).await? {
        let create = filters::Create {
            source: to.into(),
            filter: &f.name,
            kind: &f.kind,
            settings: Some(&f.settings),
        };
        client.filters().create(create).await?;
        if !f.enabled {
            let set = filters::SetEnabled {
                source: to.into(),
                filter: &f.name,
                enabled: false,
            };
            client.filters().set_enabled(set).await?;
        }
    }
    let own = client.scenes().transition_override(from.into()).await?;
    if own.name.is_some() {
        let set = scenes::SetTransitionOverride {
            scene: to.into(),
            transition: own.name.as_deref(),
            duration: own.duration,
        };
        client.scenes().set_transition_override(set).await?;
    }
    Ok(())
}

/// A scene comes on as all the others again. OBS wants a `null` for that, which obws leaves out
/// of what it sends, so this one request goes over a connection of its own.
async fn clear_transition(target: &Target, scene: &str) -> Result<(), String> {
    let ask = async {
        let url = format!("ws://{}:{}", target.host, target.port);
        let (mut ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| e.to_string())?;
        let hello = answer(&mut ws, 0).await?;
        let mut identify = serde_json::json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
        if let (Some(salt), Some(challenge)) = (
            hello["authentication"]["salt"].as_str(),
            hello["authentication"]["challenge"].as_str(),
        ) {
            let password = target.password.as_deref().unwrap_or_default();
            identify["authentication"] = proof(password, salt, challenge).into();
        }
        tell(&mut ws, 1, identify).await?;
        answer(&mut ws, 2).await?;
        let request = serde_json::json!({
            "requestType": "SetSceneSceneTransitionOverride", "requestId": "1",
            "requestData": { "sceneName": scene, "transitionName": null, "transitionDuration": null },
        });
        tell(&mut ws, 6, request).await?;
        let status = &answer(&mut ws, 7).await?["requestStatus"];
        match status["result"].as_bool() {
            Some(true) => Ok(()),
            _ => Err(status["comment"]
                .as_str()
                .unwrap_or("OBS refused")
                .to_owned()),
        }
    };
    tokio::time::timeout(Duration::from_secs(3), ask)
        .await
        .unwrap_or_else(|_| Err("OBS did not answer".into()))
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn tell(ws: &mut Socket, op: u8, d: serde_json::Value) -> Result<(), String> {
    use futures_util::SinkExt;
    let text = serde_json::json!({ "op": op, "d": d }).to_string();
    ws.send(text.into()).await.map_err(|e| e.to_string())
}

/// What the next message of kind `op` says.
async fn answer(ws: &mut Socket, op: u8) -> Result<serde_json::Value, String> {
    use futures_util::StreamExt;
    while let Some(m) = ws.next().await {
        let m = m.map_err(|e| e.to_string())?;
        let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&m.into_data()) else {
            continue;
        };
        if v["op"] == op {
            return Ok(v["d"].take());
        }
    }
    Err("OBS closed the connection".into())
}

/// The password as obs-websocket wants to see it.
fn proof(password: &str, salt: &str, challenge: &str) -> String {
    use base64::Engine;
    use sha2::Digest;
    let hash = |text: String| {
        base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(text.as_bytes()))
    };
    hash(hash(format!("{password}{salt}")) + challenge)
}

/// In studio mode viewers see the scene as it was put on: puts it on as it is now. `cut`
/// without its transition.
async fn put_again(client: &obws::Client, cut: bool) -> obws::error::Result<()> {
    let transitions = client.transitions();
    let mut back = None;
    if cut && let (Ok(now), Ok(all)) = (transitions.current().await, transitions.list().await) {
        let cut = all.transitions.iter().find(|t| t.kind == "cut_transition");
        if let Some(cut) = cut.filter(|_| now.kind != "cut_transition") {
            transitions.set_current(&cut.id.name).await?;
            back = Some(now.id.name);
        }
    }
    let scene = client.scenes().current_program_scene().await?.id.name;
    let done = client
        .scenes()
        .set_current_program_scene(scene.as_str())
        .await;
    if let Some(back) = back {
        transitions.set_current(&back).await?;
    }
    done
}

async fn collection(client: &obws::Client, name: &str, new: bool) -> Result<(), String> {
    let all = client.scene_collections();
    let done = if new {
        all.create(name).await
    } else {
        all.set_current(name).await
    };
    done.map_err(|e| error_chain(&e))
}

/// Goes to another scene collection, or a new one (the command line).
pub async fn set_collection(target: &Target, name: &str, new: bool) -> Result<(), String> {
    collection(&connect(target).await?, name, new).await
}

/// Studio mode on or off (the command line).
pub async fn set_studio(target: &Target, on: bool) -> Result<(), String> {
    let client = connect(target).await?;
    let done = client.ui().set_studio_mode_enabled(on).await;
    done.map_err(|e| error_chain(&e))
}

/// One change to the scenes, over a connection of its own (the command line).
pub async fn edit_scenes(target: &Target, edit: &ac_core::obs::SceneEdit) -> Result<(), String> {
    let client = connect(target).await?;
    scene_edit(&client, target, edit).await
}

/// Puts a scene on (the command line).
pub async fn set_scene(target: &Target, name: &str) -> Result<(), String> {
    let client = connect(target).await?;
    let done = client.scenes().set_current_program_scene(name).await;
    done.map_err(|e| error_chain(&e))
}

async fn transitions(
    client: &obws::Client,
    scenes: &[String],
) -> obws::error::Result<ac_core::obs::Transitions> {
    use ac_core::obs::{OwnTransition, Transition, Transitions};
    let millis = |d: time::Duration| d.whole_milliseconds() as u32;
    let list = client.transitions().list().await?;
    // None is chosen while OBS changes its scene collection.
    let now = client.transitions().current().await.ok();
    let mut own = std::collections::BTreeMap::new();
    for scene in scenes {
        let o = client
            .scenes()
            .transition_override(scene.as_str().into())
            .await?;
        if let Some(name) = o.name {
            let ms = o.duration.map(millis);
            own.insert(scene.clone(), OwnTransition { name, ms });
        }
    }
    Ok(Transitions {
        ms: now.as_ref().and_then(|n| n.duration).map_or(300, millis),
        current: now.map(|n| n.id.name).unwrap_or_default(),
        all: list
            .transitions
            .into_iter()
            .map(|t| Transition {
                name: t.id.name,
                kind: t.kind,
                fixed: t.fixed,
            })
            .collect(),
        own,
    })
}

/// Applies an editor change to a source of a scene.
async fn edit_item(
    client: &obws::Client,
    scene: &str,
    id: i64,
    e: &ac_core::obs::ItemEdit,
) -> obws::error::Result<()> {
    use obws::requests::scene_items as r;
    let items = client.scene_items();
    if e.remove {
        return items.remove(scene.into(), id).await;
    }
    if e.duplicate {
        let dup = r::Duplicate {
            scene: scene.into(),
            item_id: id,
            destination: None,
        };
        items.duplicate(dup).await?;
        return Ok(());
    }
    if let Some(enabled) = e.enabled {
        items
            .set_enabled(r::SetEnabled {
                scene: scene.into(),
                item_id: id,
                enabled,
            })
            .await?;
    }
    if let Some(locked) = e.locked {
        items
            .set_locked(r::SetLocked {
                scene: scene.into(),
                item_id: id,
                locked,
            })
            .await?;
    }
    if let Some(index) = e.index {
        items
            .set_index(r::SetIndex {
                scene: scene.into(),
                item_id: id,
                index,
            })
            .await?;
    }
    if let Some(mode) = e.blend.as_deref().and_then(blend_mode) {
        items
            .set_blend_mode(r::SetBlendMode {
                scene: scene.into(),
                item_id: id,
                mode,
            })
            .await?;
    }
    let transform = r::SceneItemTransform {
        position: (e.x.is_some() || e.y.is_some()).then_some(r::Position { x: e.x, y: e.y }),
        rotation: e.rotation,
        scale: (e.scale_x.is_some() || e.scale_y.is_some()).then_some(r::Scale {
            x: e.scale_x,
            y: e.scale_y,
        }),
        alignment: None,
        bounds: (e.bounds_w.is_some() || e.bounds_h.is_some()).then_some(r::Bounds {
            width: e.bounds_w,
            height: e.bounds_h,
            ..Default::default()
        }),
        crop: e.crop.map(|c| r::Crop {
            left: Some(c[0]),
            right: Some(c[1]),
            top: Some(c[2]),
            bottom: Some(c[3]),
        }),
    };
    if e.x.is_some()
        || e.y.is_some()
        || e.rotation.is_some()
        || e.scale_x.is_some()
        || e.scale_y.is_some()
        || e.bounds_w.is_some()
        || e.bounds_h.is_some()
        || e.crop.is_some()
    {
        items
            .set_transform(r::SetTransform {
                scene: scene.into(),
                item_id: id,
                transform,
            })
            .await?;
    }
    if let Some(name) = &e.name {
        client
            .inputs()
            .set_name(e.source.as_str().into(), name)
            .await?;
    }
    Ok(())
}

/// Stacks aftercast's overlay sources (Browser sources whose URL starts with one of
/// `prefixes`) in every scene in `order` (overlay names, frontmost first), in the slots
/// they already hold: every other source keeps its place.
async fn overlay_order(
    client: &obws::Client,
    prefixes: &[String],
    order: &[String],
) -> obws::error::Result<()> {
    #[derive(serde::Deserialize)]
    struct Browser {
        url: Option<String>,
    }
    // Input name to rank (0 is frontmost).
    let mut rank = std::collections::HashMap::new();
    for input in client.inputs().list(Some("browser_source")).await? {
        let name = input.id.name;
        let url = client
            .inputs()
            .settings::<Browser>(name.as_str().into())
            .await?
            .settings
            .url;
        let overlay = url.and_then(|u| {
            let rest = prefixes.iter().find_map(|p| u.strip_prefix(p.as_str()))?;
            Some(
                rest.split(['?', '#', '/'])
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            )
        });
        if let Some(r) = overlay.and_then(|o| order.iter().position(|n| *n == o)) {
            rank.insert(name, r);
        }
    }
    if rank.is_empty() {
        return Ok(());
    }
    for scene in client.scenes().list().await?.scenes {
        let id = scene.id.name.as_str();
        let mut items = client.scene_items().list(id.into()).await?;
        items.sort_by_key(|i| i.index); // bottom first
        let slots: Vec<usize> = (0..items.len())
            .filter(|&i| rank.contains_key(&items[i].source_name))
            .collect();
        if slots.len() < 2 {
            continue;
        }
        let mut overlays: Vec<_> = slots.iter().map(|&i| items[i].clone()).collect();
        overlays.sort_by_key(|i| std::cmp::Reverse(rank[&i.source_name])); // back first
        let mut want = items.clone();
        for (&slot, item) in slots.iter().zip(overlays) {
            want[slot] = item;
        }
        // Bottom up: moving an item down only shifts the ones not placed yet.
        let mut now: Vec<i64> = items.iter().map(|i| i.id).collect();
        for (index, item) in want.iter().enumerate() {
            if now[index] == item.id {
                continue;
            }
            let from = now.iter().position(|&i| i == item.id).expect("same items");
            let set = obws::requests::scene_items::SetIndex {
                scene: id.into(),
                item_id: item.id,
                index: index as u32,
            };
            client.scene_items().set_index(set).await?;
            let moved = now.remove(from);
            now.insert(index, moved);
        }
    }
    Ok(())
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

/// Scenes in OBS's order, every audio input with its mute and volume, and the sources of
/// every scene with their visibility.
async fn media(client: &obws::Client) -> obws::error::Result<Media> {
    let mut scenes = client.scenes().list().await?.scenes;
    // OBS numbers scenes from the bottom of its list; show them top first, as OBS does.
    scenes.sort_by_key(|s| std::cmp::Reverse(s.index));
    let scenes: Vec<String> = scenes.into_iter().map(|s| s.id.name).collect();
    let mut items = Vec::new();
    // Which overlay each Browser source shows, asked once per source.
    let mut overlays: std::collections::HashMap<String, Option<String>> = Default::default();
    for scene in &scenes {
        let mut list = client.scene_items().list(scene.as_str().into()).await?;
        list.sort_by_key(|i| std::cmp::Reverse(i.index));
        for item in list {
            let enabled = client
                .scene_items()
                .enabled(scene.as_str().into(), item.id)
                .await?;
            let overlay = if item.input_kind.as_deref() == Some("browser_source") {
                if !overlays.contains_key(&item.source_name) {
                    let url = client
                        .inputs()
                        .settings::<serde_json::Value>(item.source_name.as_str().into())
                        .await
                        .ok()
                        .and_then(|s| {
                            s.settings["url"]
                                .as_str()
                                .and_then(ac_core::obs::overlay_name)
                        });
                    overlays.insert(item.source_name.clone(), url);
                }
                overlays[&item.source_name].clone()
            } else {
                None
            };
            items.push(Item {
                scene: scene.clone(),
                source: item.source_name,
                id: item.id,
                enabled,
                overlay,
                kind: item.input_kind.unwrap_or_default(),
            });
        }
    }
    let mut audio = Vec::new();
    for input in client.inputs().list(None).await? {
        let name = input.id.name;
        // Inputs without audio refuse GetInputMute.
        let Ok(muted) = client.inputs().muted(name.as_str().into()).await else {
            continue;
        };
        let volume_db = client
            .inputs()
            .volume(name.as_str().into())
            .await
            .map_or(0.0, |v| f64::from(v.db));
        audio.push(Audio {
            name,
            kind: input.kind,
            muted,
            volume_db,
        });
    }
    let mut devices = Vec::new();
    for input in client.inputs().list(None).await? {
        // The setting holding the device, per capture kind.
        let (video, property) = match input.kind.as_str() {
            "dshow_input" => (true, "video_device_id"),
            "av_capture_input" | "macos-avcapture" | "av_capture_input_v2" => (true, "device"),
            "v4l2_input" => (true, "device_id"),
            kind if kind.contains("input_capture") => (false, "device_id"),
            _ => continue,
        };
        let name = input.id.name;
        if let Some(device) = device_name(client, &name, property).await {
            devices.push(ac_core::obs::Device {
                input: name,
                video,
                name: device,
            });
        }
    }
    Ok(Media {
        camera: client.virtual_cam().status().await.unwrap_or(false),
        transitions: transitions(client, &scenes).await?,
        studio: client.ui().studio_mode_enabled().await.unwrap_or(false),
        collections: client
            .scene_collections()
            .list()
            .await
            .map(|c| ac_core::obs::Collections {
                all: c.collections,
                current: c.current,
            })
            .unwrap_or_default(),
        scenes,
        audio,
        items,
        devices,
    })
}

/// The name OBS shows for the device `input` uses: the list item matching its setting.
async fn device_name(client: &obws::Client, input: &str, property: &str) -> Option<String> {
    let settings = client
        .inputs()
        .settings::<serde_json::Value>(input.into())
        .await
        .ok()?
        .settings;
    // Unset means OBS's default device.
    let value = settings
        .get(property)
        .cloned()
        .unwrap_or_else(|| serde_json::Value::String("default".into()));
    let items = client
        .inputs()
        .properties_list_property_items(input.into(), property)
        .await
        .ok()?;
    items
        .into_iter()
        .find(|i| i.value == value)
        .map(|i| i.name)
        .filter(|n| !n.is_empty())
}

/// Adds or removes the high-volume audio meters event from the default subscriptions.
async fn subscribe_meters(client: &obws::Client, on: bool) -> obws::error::Result<()> {
    use obws::requests::EventSubscription as E;
    let events = if on {
        E::ALL | E::INPUT_VOLUME_METERS
    } else {
        E::ALL
    };
    client.reidentify(events).await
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

async fn snapshot(client: &obws::Client) -> obws::error::Result<Snapshot> {
    let media = media(client).await?;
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
mod tests {
    use super::*;

    #[test]
    fn parses_urls() {
        let t = Target::parse("ws://127.0.0.1:4455", Some(String::new())).unwrap();
        assert_eq!(
            (t.host.as_str(), t.port, t.password),
            ("127.0.0.1", 4455, None)
        );
        let t = Target::parse("localhost", Some("pw".into())).unwrap();
        assert_eq!((t.host.as_str(), t.port), ("localhost", 4455));
        assert!(Target::parse("ws://h:x", None).is_err());
        assert!(Target::parse("wss://h:1", None).is_err());
    }

    #[test]
    fn answers_the_challenge() {
        // The example in the obs-websocket protocol's own description.
        let salt = "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=";
        let challenge = "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=";
        assert_eq!(
            proof("supersecretpassword", salt, challenge),
            "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
        );
    }

    #[test]
    fn blend_modes_there_and_back() {
        for name in [
            "normal", "additive", "subtract", "screen", "multiply", "lighten", "darken",
        ] {
            assert_eq!(blend_name(blend_mode(name).unwrap()), name);
        }
        assert!(blend_mode("else").is_none());
    }

    #[test]
    fn translates_obs_events() {
        let json = r#"{"outputActive":true,"outputState":"OBS_WEBSOCKET_OUTPUT_STARTED","outputPath":"D:/a.mkv"}"#;
        let fields: serde_json::Value = serde_json::from_str(json).unwrap();
        let event: ObsEvent = serde_json::from_value(serde_json::json!({
            "eventType": "RecordStateChanged",
            "eventData": fields,
        }))
        .unwrap();
        assert_eq!(
            translate(event),
            Some(Update::Record {
                state: OutputState::Started,
                path: Some("D:/a.mkv".into())
            })
        );
        assert_eq!(output_state(ObsOutput::Stopping), None);
        assert_eq!(
            output_state(ObsOutput::Reconnected),
            Some(OutputState::Started)
        );
    }
}
