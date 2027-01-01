//! The pretend OBS of `--mock`: scenes with sources that can be moved, hidden, added and
//! filtered, so the app's pages can be tried without OBS. It answers as the real one does.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ac_core::obs::{Audio, FilterDetail, Item, ItemDetail, ItemEdit, Media};
use ac_core::obs::{OwnTransition, SceneDetail, SceneEdit, SourceDetail, SourceEdit};
use ac_core::obs::{Transition, Transitions};
use ac_obs::{Request, Update};
use serde_json::{Value, json};

const FILTERS: [&str; 5] = [
    "color_filter_v2",
    "chroma_key_filter_v2",
    "crop_filter",
    "sharpness_filter_v2",
    "mask_filter_v2",
];
const KINDS: [&str; 9] = [
    "dshow_input",
    "monitor_capture",
    "window_capture",
    "browser_source",
    "text_gdiplus_v3",
    "image_source",
    "ffmpeg_source",
    "color_source_v3",
    "wasapi_input_capture",
];

type Scenes = BTreeMap<String, Vec<ItemDetail>>;

pub struct Fake {
    scenes: Scenes,
    sources: BTreeMap<String, SourceDetail>,
    names: Vec<String>,
    transitions: Transitions,
    camera: bool,
    studio: bool,
    collection: String,
    /// The names and scenes of the other collections.
    shelf: BTreeMap<String, (Vec<String>, Scenes)>,
    next: i64,
    /// `obs.jpg` is what a scene shows, `obs/<source>.jpg` or `.png` one source.
    dir: PathBuf,
}

impl Fake {
    /// Every scene, the main one with a screen, a camera and the overlays shown on it.
    pub fn new(scenes: &ac_core::config::ObsScenes, dir: PathBuf) -> Self {
        let mut names: Vec<String> = Vec::new();
        for s in scenes.all() {
            if !names.iter().any(|n| n == s) {
                names.push(s.to_owned());
            }
        }
        let mut fake = Self {
            scenes: names.iter().map(|n| (n.clone(), Vec::new())).collect(),
            sources: BTreeMap::new(),
            names,
            camera: false,
            studio: false,
            collection: "Streaming".into(),
            shelf: BTreeMap::new(),
            transitions: Transitions {
                all: [
                    ("Cut", "cut_transition"),
                    ("Fade", "fade_transition"),
                    ("Swipe", "swipe_transition"),
                ]
                .map(|(name, kind)| Transition {
                    name: name.into(),
                    kind: kind.into(),
                    fixed: name == "Cut",
                })
                .to_vec(),
                current: "Fade".into(),
                ms: 300,
                own: BTreeMap::new(),
            },
            next: 1,
            dir,
        };
        let main = scenes.main.clone();
        let camera = fake.add(&main, "dshow_input", "Camera", json!({}));
        let screen = fake.add(&main, "monitor_capture", "Screen", json!({}));
        let place = ItemEdit {
            x: Some(1376.0),
            y: Some(708.0),
            scale_x: Some(0.25),
            scale_y: Some(0.25),
            ..ItemEdit::default()
        };
        fake.edit(&main, camera, place);
        let back = ItemEdit {
            index: Some(0),
            locked: Some(true),
            ..ItemEdit::default()
        };
        fake.edit(&main, screen, back);
        for o in ["status", "now", "chapters", "keys", "question", "alert"] {
            fake.overlay(&main, o);
        }
        fake.overlay(&scenes.brb.clone(), "brb");
        fake.overlay(&scenes.starting.clone(), "starting");
        fake
    }

    pub fn has(&self, scene: &str) -> bool {
        self.names.iter().any(|n| n == scene)
    }

    fn overlay(&mut self, scene: &str, id: &str) {
        let url = json!({ "url": format!("/overlay/{id}"), "width": 1920, "height": 1080 });
        self.add(scene, "browser_source", &format!("aftercast {id}"), url);
    }

    fn add(&mut self, scene: &str, kind: &str, name: &str, settings: Value) -> i64 {
        let id = self.next;
        self.next += 1;
        let items = self.scenes.entry(scene.to_owned()).or_default();
        items.push(ItemDetail {
            id,
            source: name.into(),
            kind: kind.into(),
            enabled: true,
            index: items.len() as u32,
            width: 1920.0,
            height: 1080.0,
            scale_x: 1.0,
            scale_y: 1.0,
            source_w: 1920.0,
            source_h: 1080.0,
            alignment: 5,
            blend: "normal".into(),
            ..ItemDetail::default()
        });
        let choices = match kind {
            "dshow_input" => vec![
                ("Logitech BRIO".to_owned(), json!("brio")),
                ("OBS Virtual Camera".to_owned(), json!("virtual")),
            ],
            _ => Vec::new(),
        };
        let defaults = match kind {
            "dshow_input" => json!({ "video_device_id": "brio", "active": true }),
            "monitor_capture" => json!({ "capture_cursor": true, "monitor": 0 }),
            "text_gdiplus_v3" => json!({ "text": "", "outline": false }),
            "browser_source" => json!({ "url": "", "width": 1920, "height": 1080, "css": "" }),
            _ => json!({}),
        };
        self.sources
            .entry(name.into())
            .or_insert_with(|| SourceDetail {
                source: name.into(),
                kind: kind.into(),
                settings,
                defaults,
                choices: if choices.is_empty() {
                    BTreeMap::new()
                } else {
                    [("video_device_id".to_owned(), choices)].into()
                },
                filters: Vec::new(),
                filter_kinds: FILTERS.map(String::from).to_vec(),
            });
        id
    }

    pub fn media(&self) -> Media {
        let audio = [
            ("Mic/Aux", "wasapi_input_capture"),
            ("Desktop Audio", "wasapi_output_capture"),
        ];
        Media {
            camera: self.camera,
            studio: self.studio,
            collections: ac_core::obs::Collections {
                all: std::iter::once(&self.collection)
                    .chain(self.shelf.keys())
                    .cloned()
                    .collect(),
                current: self.collection.clone(),
            },
            transitions: self.transitions.clone(),
            scenes: self.names.clone(),
            audio: audio
                .map(|(name, kind)| Audio {
                    name: name.into(),
                    kind: kind.into(),
                    muted: false,
                    volume_db: 0.0,
                })
                .to_vec(),
            items: self
                .names
                .iter()
                .flat_map(|s| self.scenes[s].iter().map(move |i| (s, i)))
                .map(|(s, i)| Item {
                    scene: s.clone(),
                    source: i.source.clone(),
                    id: i.id,
                    enabled: i.enabled,
                    overlay: i.source.strip_prefix("aftercast ").map(String::from),
                    kind: i.kind.clone(),
                })
                .collect(),
            devices: Vec::new(),
        }
    }

    fn detail(&self, scene: &str) -> Update {
        Update::Items(SceneDetail {
            scene: scene.into(),
            canvas: [1920.0, 1080.0],
            items: self.scenes.get(scene).cloned().unwrap_or_default(),
            input_kinds: KINDS.map(String::from).to_vec(),
        })
    }

    fn edit(&mut self, scene: &str, id: i64, e: ItemEdit) {
        if let Some(name) = &e.name {
            for i in self.scenes.values_mut().flatten() {
                if i.source == e.source {
                    i.source.clone_from(name);
                }
            }
            if let Some(mut s) = self.sources.remove(&e.source) {
                s.source.clone_from(name);
                self.sources.insert(name.clone(), s);
            }
            return;
        }
        let Some(items) = self.scenes.get_mut(scene) else {
            return;
        };
        let Some(at) = items.iter().position(|i| i.id == id) else {
            return;
        };
        if e.remove {
            items.remove(at);
        } else if e.duplicate {
            let copy = ItemDetail {
                id: self.next,
                ..items[at].clone()
            };
            self.next += 1;
            if let Some(to) = e.to.filter(|to| to != scene) {
                let other = self.scenes.entry(to).or_default();
                let index = other.len() as u32;
                other.push(ItemDetail { index, ..copy });
                return;
            }
            items.insert(at + 1, copy);
        } else {
            let i = &mut items[at];
            let set = |to: &mut f32, v: Option<f32>| *to = v.unwrap_or(*to);
            set(&mut i.x, e.x);
            set(&mut i.y, e.y);
            set(&mut i.scale_x, e.scale_x);
            set(&mut i.scale_y, e.scale_y);
            set(&mut i.rotation, e.rotation);
            i.crop = e.crop.unwrap_or(i.crop);
            i.enabled = e.enabled.unwrap_or(i.enabled);
            i.locked = e.locked.unwrap_or(i.locked);
            i.blend = e.blend.unwrap_or_else(|| i.blend.clone());
            i.width = i.source_w * i.scale_x;
            i.height = i.source_h * i.scale_y;
            if let Some(to) = e.index {
                let item = items.remove(at);
                items.insert((to as usize).min(items.len()), item);
            }
        }
        for (n, i) in items.iter_mut().enumerate() {
            i.index = n as u32;
        }
    }

    fn edit_scene(&mut self, edit: SceneEdit) -> Vec<Update> {
        let mut out = Vec::new();
        match edit {
            SceneEdit::New { name } => {
                self.names.push(name.clone());
                self.scenes.insert(name, Vec::new());
            }
            SceneEdit::Copy { scene, name } => {
                let mut items = self.scenes.get(&scene).cloned().unwrap_or_default();
                for i in &mut items {
                    i.id = self.next;
                    self.next += 1;
                }
                self.names.push(name.clone());
                self.scenes.insert(name, items);
            }
            SceneEdit::Rename { scene, name } => {
                if let Some(at) = self.names.iter().position(|n| *n == scene) {
                    self.names[at].clone_from(&name);
                    let items = self.scenes.remove(&scene).unwrap_or_default();
                    self.scenes.insert(name.clone(), items);
                    if let Some(own) = self.transitions.own.remove(&scene) {
                        self.transitions.own.insert(name.clone(), own);
                    }
                    out.push(Update::SceneRenamed {
                        from: scene,
                        to: name,
                    });
                }
            }
            SceneEdit::Remove { scene, .. } => {
                self.names.retain(|n| *n != scene);
                self.scenes.remove(&scene);
            }
            SceneEdit::Transition { scene, name, ms } => match (scene, name) {
                (Some(scene), Some(name)) => {
                    let own = OwnTransition { name, ms };
                    self.transitions.own.insert(scene, own);
                }
                (Some(scene), None) => {
                    self.transitions.own.remove(&scene);
                }
                (None, name) => {
                    let t = &mut self.transitions;
                    t.current = name.unwrap_or_else(|| t.current.clone());
                    t.ms = ms.unwrap_or(t.ms);
                }
            },
        }
        out.push(Update::Media(self.media()));
        out
    }

    fn edit_source(&mut self, name: &str, e: SourceEdit) {
        let Some(s) = self.sources.get_mut(name) else {
            return;
        };
        let lay = |to: &mut Value, new: Option<Value>| {
            if let (Some(to), Some(Value::Object(new))) = (to.as_object_mut(), new) {
                to.extend(new);
            }
        };
        lay(&mut s.settings, e.settings);
        if let Some(kind) = e.add_filter {
            s.filters.push(FilterDetail {
                name: e.filter.clone(),
                kind,
                enabled: true,
                settings: json!({}),
                defaults: json!({ "brightness": 0.0, "contrast": 0.0, "opacity": 1.0 }),
                ..FilterDetail::default()
            });
        }
        if e.filter_remove {
            s.filters.retain(|f| f.name != e.filter);
        } else if let Some(at) = s.filters.iter().position(|f| f.name == e.filter) {
            let f = &mut s.filters[at];
            f.enabled = e.filter_enabled.unwrap_or(f.enabled);
            lay(&mut f.settings, e.filter_settings);
            if let Some(to) = e.filter_index {
                let f = s.filters.remove(at);
                s.filters.insert((to as usize).min(s.filters.len()), f);
            }
        }
        for (n, f) in s.filters.iter_mut().enumerate() {
            f.index = n as u32;
        }
    }

    fn shot(&self, of: &str) -> Option<Update> {
        use base64::Engine;
        let own = |x: &str| std::fs::read(self.dir.join(format!("obs/{of}.{x}")));
        let (kind, bytes) = own("png")
            .map(|b| ("png", b))
            .or_else(|_| own("jpg").map(|b| ("jpeg", b)))
            .or_else(|_| std::fs::read(self.dir.join("obs.jpg")).map(|b| ("jpeg", b)))
            .ok()?;
        let text = base64::engine::general_purpose::STANDARD.encode(bytes);
        Some(Update::Shot(format!("data:image/{kind};base64,{text}")))
    }

    /// What OBS would report back.
    pub fn answer(&mut self, request: Request) -> Vec<Update> {
        match request {
            Request::Mute { input, muted } => vec![Update::Mute { input, muted }],
            Request::Volume { input, db } => vec![Update::Volume { input, db }],
            Request::ItemEnabled { scene, id, enabled } => {
                let edit = ItemEdit {
                    enabled: Some(enabled),
                    ..ItemEdit::default()
                };
                self.edit(&scene, id, edit);
                vec![Update::ItemEnabled { scene, id, enabled }]
            }
            Request::Items { scene } => vec![self.detail(&scene)],
            Request::Scene(edit) => self.edit_scene(edit),
            Request::Studio(on) => {
                self.studio = on;
                vec![Update::Studio(on)]
            }
            Request::Collection { name, .. } => {
                let empty = || (vec!["Scene".to_owned()], [("Scene".into(), vec![])].into());
                let (names, scenes) = self.shelf.remove(&name).unwrap_or_else(empty);
                let was = std::mem::replace(&mut self.collection, name);
                let names = std::mem::replace(&mut self.names, names);
                let scenes = std::mem::replace(&mut self.scenes, scenes);
                self.shelf.insert(was, (names, scenes));
                vec![
                    Update::Scene(self.names[0].clone()),
                    Update::Media(self.media()),
                ]
            }
            Request::EditItem { scene, id, edit } => {
                let seen = edit.to.clone().unwrap_or_else(|| scene.clone());
                self.edit(&scene, id, edit);
                vec![Update::Media(self.media()), self.detail(&seen)]
            }
            Request::AddSource {
                scene,
                kind,
                name,
                settings,
            } => {
                self.add(&scene, &kind, &name, settings);
                vec![Update::Media(self.media()), self.detail(&scene)]
            }
            Request::AddBrowser {
                scene, source, url, ..
            } => {
                self.add(&scene, "browser_source", &source, json!({ "url": url }));
                vec![Update::Media(self.media()), self.detail(&scene)]
            }
            // A scene has filters too.
            Request::Source { name } if self.has(&name) && !self.sources.contains_key(&name) => {
                self.sources.insert(
                    name.clone(),
                    SourceDetail {
                        source: name.clone(),
                        filter_kinds: FILTERS.map(String::from).to_vec(),
                        ..SourceDetail::default()
                    },
                );
                self.answer(Request::Source { name })
            }
            Request::Source { name } => self
                .sources
                .get(&name)
                .map(|s| Update::Source(s.clone()))
                .into_iter()
                .collect(),
            Request::EditSource { name, edit } => {
                self.edit_source(&name, edit);
                self.answer(Request::Source { name })
            }
            Request::Record(action) => {
                use ac_core::command::OutputAction as A;
                use ac_core::event::OutputState as S;
                let state = match action {
                    A::Start => S::Started,
                    A::Stop => S::Stopped,
                    A::Pause => S::Paused,
                    A::Resume => S::Resumed,
                };
                let path = (action == A::Start).then(|| "D:/OBS/mock.mkv".to_owned());
                vec![Update::Record { state, path }]
            }
            Request::Stream(on) => {
                use ac_core::event::OutputState as S;
                vec![Update::Stream(if on { S::Started } else { S::Stopped })]
            }
            Request::StartVirtualCam | Request::StopVirtualCam => {
                self.camera = matches!(request, Request::StartVirtualCam);
                vec![Update::Camera(self.camera)]
            }
            Request::Shot { scene, .. } => self.shot(&scene).into_iter().collect(),
            // The fake OBS has no audio to measure.
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_move_restack_and_go() {
        let scenes = ac_core::Config::default().obs.scenes;
        let mut obs = Fake::new(&scenes, PathBuf::new());
        let main = scenes.main.clone();
        let items = |u: &[Update]| match u.last() {
            Some(Update::Items(d)) => d.items.clone(),
            other => panic!("{other:?}"),
        };
        let first = items(&obs.answer(Request::Items {
            scene: main.clone(),
        }));
        assert_eq!(first[0].source, "Screen");
        let edit = |edit| Request::EditItem {
            scene: main.clone(),
            id: 1,
            edit,
        };
        let front = items(&obs.answer(edit(ItemEdit {
            index: Some(99),
            scale_x: Some(0.5),
            ..ItemEdit::default()
        })));
        let camera = front.last().unwrap();
        assert_eq!((camera.source.as_str(), camera.width), ("Camera", 960.0));
        // A copy into another scene leaves this one as it is.
        let to = scenes.brb.clone();
        let other = items(&obs.answer(edit(ItemEdit {
            duplicate: true,
            to: Some(to),
            ..ItemEdit::default()
        })));
        assert_eq!(other.last().unwrap().source, "Camera");
        let left = items(&obs.answer(edit(ItemEdit {
            remove: true,
            ..ItemEdit::default()
        })));
        assert_eq!(left.len(), first.len() - 1);
    }
}
