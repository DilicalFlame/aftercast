//! `plugin.toml` read and checked.

use super::*;

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawManifest {
    pub(super) overlay: RawOverlay,
    pub(super) frame: RawFrame,
    pub(super) dock: Option<RawDock>,
    pub(super) capabilities: RawCaps,
    pub(super) skin: Vec<RawSkin>,
    pub(super) param: Vec<RawParam>,
    pub(super) scenario: Vec<RawScenario>,
    pub(super) part: Vec<RawPart>,
    pub(super) migrate: Vec<RawMigrate>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawMigrate {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) invert: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawPart {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) resizable: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawOverlay {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) version: String,
    pub(super) api: u32,
    pub(super) entry: String,
    pub(super) description: String,
    pub(super) author: String,
    pub(super) license: String,
    pub(super) homepage: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawDock {
    pub(super) label: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawFrame {
    pub(super) x: Option<i16>,
    pub(super) y: Option<i16>,
    pub(super) width: Option<u16>,
    pub(super) height: Option<u16>,
    pub(super) size: Option<u16>,
    pub(super) align: Option<Align>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawCaps {
    pub(super) reads: Vec<String>,
    pub(super) audio: bool,
    pub(super) network: Vec<String>,
    pub(super) media: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawSkin {
    pub(super) id: String,
    pub(super) name: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawParam {
    pub(super) key: String,
    #[serde(rename = "type")]
    pub(super) kind: String,
    pub(super) label: String,
    pub(super) default: Option<toml::Value>,
    pub(super) min: Option<f64>,
    pub(super) max: Option<f64>,
    pub(super) step: Option<f64>,
    pub(super) options: Vec<String>,
    pub(super) group: String,
    pub(super) help: String,
    pub(super) in_bar: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RawScenario {
    pub(super) name: String,
    pub(super) state: toml::Table,
}

/// A plugin id: 1 to 32 of `a-z 0-9 - _`, not one of the host's own path names.
pub fn id_ok(id: &str) -> bool {
    config::skin_name_ok(id) && !RESERVED.contains(&id)
}

pub(super) fn json_of(v: &toml::Value) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

pub(super) fn default_of(kind: &str, given: Option<&toml::Value>, options: &[String]) -> Value {
    match given {
        Some(v) => json_of(v),
        None => match kind {
            "number" | "range" => json!(0),
            "bool" => json!(false),
            "color" => json!("#ffffff"),
            "select" => json!(options.first().cloned().unwrap_or_default()),
            "list" => json!([]),
            _ => json!(""),
        },
    }
}

/// Whether `v` has the JSON type that a param of `kind` takes (and is in range).
pub(super) fn value_fits(p: &Param, v: &Value) -> bool {
    match p.kind.as_str() {
        "number" | "range" => v
            .as_f64()
            .is_some_and(|n| p.min.is_none_or(|m| n >= m) && p.max.is_none_or(|m| n <= m)),
        "bool" => v.is_boolean(),
        "color" => v.as_str().is_some_and(|c| config::rgb(c).is_some()),
        "select" => v.as_str().is_some_and(|s| p.options.iter().any(|o| o == s)),
        "list" => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
        _ => v.is_string(),
    }
}

impl Plugin {
    /// Reads and checks `<dir>/overlay.toml` and that the entry is there.
    pub fn load(dir: &Path) -> Result<Plugin, String> {
        Self::load_with(dir, true)
    }

    /// [`Plugin::load`] without the entry having to exist yet (a project that is not built).
    pub fn load_unbuilt(dir: &Path) -> Result<Plugin, String> {
        Self::load_with(dir, false)
    }

    pub(super) fn load_with(dir: &Path, entry_must_exist: bool) -> Result<Plugin, String> {
        let path = dir.join("overlay.toml");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(
            dir,
            &path.display().to_string(),
            &text,
            entry_must_exist,
            None,
        )
    }

    /// A plugin that ships inside aftercast (see [`BUILT_IN`]).
    pub fn load_built_in(
        files: &'static [(&'static str, &'static [u8])],
    ) -> Result<Plugin, String> {
        let text = files
            .iter()
            .find(|(n, _)| *n == "overlay.toml")
            .and_then(|(_, b)| std::str::from_utf8(b).ok())
            .ok_or("a built-in plugin without an overlay.toml")?;
        Self::parse(
            Path::new(""),
            "built-in overlay.toml",
            text,
            true,
            Some(files),
        )
    }

    /// Whether this plugin takes the place of one that ships with aftercast (same id).
    pub fn overrides_system(&self) -> bool {
        !self.is_built_in() && built_in_plugins().iter().any(|b| b.id == self.id)
    }

    pub fn is_built_in(&self) -> bool {
        self.built_in.is_some()
    }

    pub(super) fn parse(
        dir: &Path,
        label: &str,
        text: &str,
        entry_must_exist: bool,
        built_in: Option<&'static [(&'static str, &'static [u8])]>,
    ) -> Result<Plugin, String> {
        let raw: RawManifest = toml::from_str(text).map_err(|e| format!("{label}: {e}"))?;
        let o = raw.overlay;
        if !id_ok(&o.id) {
            return Err(format!(
                "overlay.id {:?}: 1 to 32 of a-z 0-9 - _, and not one of {}",
                o.id,
                RESERVED.join(", ")
            ));
        }
        if o.name.trim().is_empty() {
            return Err("overlay.name is required".into());
        }
        if o.api == 0 {
            return Err("overlay.api is required (this host speaks 1)".into());
        }
        if o.api > API {
            return Err(format!(
                "this plugin is for API {}; this aftercast speaks {API}: update aftercast",
                o.api
            ));
        }
        let entry = if o.entry.is_empty() {
            "index.html".into()
        } else {
            o.entry
        };
        if !safe_rel(&entry) || !entry.ends_with(".html") {
            return Err(format!(
                "overlay.entry {entry:?}: a .html file inside the folder"
            ));
        }
        let present = match built_in {
            Some(files) => files.iter().any(|(n, _)| *n == entry),
            None => dir.join(&entry).is_file(),
        };
        if entry_must_exist && !present {
            return Err(format!("the entry {entry:?} is not in the folder"));
        }
        let f = raw.frame;
        let frame = ManifestFrame {
            x: f.x.unwrap_or(0),
            y: f.y.unwrap_or(0),
            width: f.width.unwrap_or(1920),
            height: f.height.unwrap_or(1080),
            size: f.size.unwrap_or(100),
            align: f.align.unwrap_or(Align::Left),
        };
        if frame.width == 0 || frame.height == 0 || !(10..=400).contains(&frame.size) {
            return Err("frame: width and height above 0, size 10 to 400".into());
        }
        // The label goes into the theme's CSS: letters, digits, space and - only.
        let dock = match raw.dock {
            None => None,
            Some(d) => {
                let label = if d.label.is_empty() {
                    o.name.clone()
                } else {
                    d.label
                };
                if label.chars().count() > 12
                    || !label
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
                {
                    return Err(format!(
                        "dock.label {label:?}: up to 12 letters, digits, spaces and -"
                    ));
                }
                Some(label)
            }
        };
        let mut skins = Vec::new();
        for s in raw.skin {
            if !config::skin_name_ok(&s.id) {
                return Err(format!("skin id {:?}: a-z 0-9 - _", s.id));
            }
            let name = if s.name.is_empty() {
                s.id.clone()
            } else {
                s.name
            };
            skins.push((s.id, name));
        }
        let mut params: Vec<Param> = Vec::new();
        for p in raw.param {
            if p.key.is_empty()
                || !p
                    .key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(format!("param key {:?}: letters, digits and _", p.key));
            }
            if params.iter().any(|q| q.key == p.key) {
                return Err(format!("param {:?} is declared twice", p.key));
            }
            if !PARAM_KINDS.contains(&p.kind.as_str()) {
                return Err(format!(
                    "param {:?}: type {:?} is not one of {}",
                    p.key,
                    p.kind,
                    PARAM_KINDS.join(", ")
                ));
            }
            if p.kind == "select" && p.options.is_empty() {
                return Err(format!("param {:?}: a select needs options", p.key));
            }
            let default = default_of(&p.kind, p.default.as_ref(), &p.options);
            let param = Param {
                label: if p.label.is_empty() {
                    p.key.clone()
                } else {
                    p.label
                },
                key: p.key,
                kind: p.kind,
                default,
                min: p.min,
                max: p.max,
                step: p.step,
                options: p.options,
                group: p.group,
                help: p.help,
                in_bar: p.in_bar.unwrap_or(true),
            };
            if !value_fits(&param, &param.default) {
                return Err(format!(
                    "param {:?}: the default {} does not fit its type",
                    param.key, param.default
                ));
            }
            params.push(param);
        }
        let scenarios = raw
            .scenario
            .into_iter()
            .map(|s| Scenario {
                name: s.name,
                state: json_of(&toml::Value::Table(s.state)),
            })
            .collect();
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut resizable_parts: Vec<String> = Vec::new();
        for p in raw.part {
            if !config::skin_name_ok(&p.id) {
                return Err(format!("part id {:?}: a-z 0-9 - _", p.id));
            }
            if parts.iter().any(|(id, _)| *id == p.id) {
                return Err(format!("part {:?} is declared twice", p.id));
            }
            let label = if p.label.is_empty() {
                p.id.clone()
            } else {
                p.label
            };
            if p.resizable {
                resizable_parts.push(p.id.clone());
            }
            parts.push((p.id, label));
        }
        let mut migrate = Vec::new();
        for m in raw.migrate {
            if !params.iter().any(|p| p.key == m.to) || m.from.is_empty() {
                return Err(format!(
                    "migrate {:?} to {:?}: the target is not a param",
                    m.from, m.to
                ));
            }
            migrate.push((m.from, m.to, m.invert));
        }
        let c = raw.capabilities;
        Ok(Plugin {
            id: o.id,
            name: o.name,
            version: o.version,
            entry,
            description: o.description,
            author: o.author,
            license: o.license,
            homepage: o.homepage,
            dir: dir.to_path_buf(),
            built_in,
            frame,
            dock,
            caps: Caps {
                reads: c.reads,
                audio: c.audio,
                network: c.network,
                media: c.media,
            },
            skins,
            params,
            scenarios,
            parts,
            resizable_parts,
            migrate,
        })
    }

    /// Whether `v` is a value this plugin's param `key` accepts.
    pub fn accepts(&self, key: &str, v: &Value) -> bool {
        self.params
            .iter()
            .find(|p| p.key == key)
            .is_some_and(|p| value_fits(p, v))
    }

    /// The overlay this plugin replaces, when its id is a built-in name.
    pub fn replaces(&self) -> bool {
        crate::OVERLAYS.contains(&self.id.as_str())
    }

    /// The param values in effect: manifest defaults, then `[plugins.<id>.params]` where the
    /// value has the right type.
    pub fn params_in_effect(&self, cfg: Option<&PluginCfg>) -> Value {
        let mut out = Map::new();
        for p in &self.params {
            let set = cfg
                .and_then(|c| c.params.get(&p.key))
                .map(json_of)
                .filter(|v| value_fits(p, v));
            out.insert(p.key.clone(), set.unwrap_or_else(|| p.default.clone()));
        }
        Value::Object(out)
    }

    /// The frame this plugin has: the manifest's, then `[plugins.<id>]`.
    pub fn frame_in_effect(&self, cfg: Option<&PluginCfg>) -> Frame {
        let mut f = config::Framed::<0>::default().0;
        f.x = self.frame.x;
        f.y = self.frame.y;
        f.width = self.frame.width;
        f.height = self.frame.height;
        f.size = self.frame.size;
        f.align = self.frame.align;
        if let Some(c) = cfg {
            f.x = c.x.unwrap_or(f.x);
            f.y = c.y.unwrap_or(f.y);
            f.width = c.width.filter(|w| *w > 0).unwrap_or(f.width);
            f.height = c.height.filter(|h| *h > 0).unwrap_or(f.height);
            f.size = c.size.filter(|s| (10..=400).contains(s)).unwrap_or(f.size);
            f.rotate = c.rotate.unwrap_or(f.rotate);
            f.align = c.align.unwrap_or(f.align);
            f.bg =
                c.bg.clone()
                    .filter(|b| b.is_empty() || config::rgb(b).is_some())
                    .unwrap_or_default();
            f.opacity = c.opacity.filter(|o| *o <= 100).unwrap_or(f.opacity);
            f.skin = c.skin.clone();
            f.dock = c.dock && self.dock.is_some();
            f.pin = c.pin;
        }
        f
    }

    /// What the editor needs to know: everything but the plugin's folder.
    pub fn manifest_json(&self) -> Value {
        let params: Vec<Value> = self
            .params
            .iter()
            .map(|p| {
                json!({ "key": p.key, "type": p.kind, "label": p.label, "default": p.default,
                        "min": p.min, "max": p.max, "step": p.step, "options": p.options,
                        "group": p.group, "help": p.help, "in_bar": p.in_bar })
            })
            .collect();
        json!({
            "id": self.id, "name": self.name, "version": self.version,
            "description": self.description, "author": self.author, "license": self.license,
            "homepage": self.homepage, "replaces": self.replaces(), "dock": self.dock,
            "frame": { "x": self.frame.x, "y": self.frame.y, "width": self.frame.width,
                       "height": self.frame.height, "size": self.frame.size,
                       "align": self.frame.align.name() },
            "capabilities": { "reads": self.caps.reads, "audio": self.caps.audio,
                              "network": self.caps.network, "media": self.caps.media },
            "skins": self.skins.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
            "params": params,
            "parts": self.parts.iter().map(|(id, label)| json!({ "id": id, "label": label, "resizable": self.resizable_parts.contains(id) })).collect::<Vec<_>>(),
            "scenarios": self.scenarios.iter().map(|s| json!({ "name": s.name, "state": s.state })).collect::<Vec<_>>(),
        })
    }

    /// The lines `plugin add` shows before installing.
    pub fn permissions(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.overrides_system() {
            out.push(format!(
                "replaces the {} overlay that ships with aftercast",
                self.id
            ));
        }
        if !self.caps.reads.is_empty() {
            out.push(format!("listens to: {}", self.caps.reads.join(", ")));
        }
        if self.caps.audio {
            out.push("plays sound".into());
        }
        if !self.caps.media.is_empty() {
            out.push(format!("reads playlists: {}", self.caps.media.join(", ")));
        }
        if !self.caps.network.is_empty() {
            out.push(format!("talks to: {}", self.caps.network.join(", ")));
        }
        if out.is_empty() {
            out.push("asks for nothing".into());
        }
        out
    }
}
