//! The models this computer has or can fetch: the list of python/models.json, what of it is
//! here, and how one comes and goes.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ac_core::Home;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::{Ctx, Result, read_json, tool, write_json};

pub(crate) const LIST: &str = include_str!("../../../python/models.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// What it does for whoever uses Aftercast.
    #[serde(rename = "use")]
    pub does: String,
    pub licence: String,
    /// On Hugging Face; else its files lie in `dir` under their own names.
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    dir: String,
    #[serde(deserialize_with = "rows")]
    files: Vec<Listed>,
}

/// A file's name and size, and what python/models.py reads beside: its checksum, its address.
type Listed = (String, u64);

/// The file as it is listed, one row: name, size, then words.
fn rows<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Vec<Listed>, D::Error> {
    let all = Vec::<Vec<serde_json::Value>>::deserialize(d)?;
    let row =
        |r: Vec<serde_json::Value>| Some((r.first()?.as_str()?.to_owned(), r.get(1)?.as_u64()?));
    (all.into_iter().map(row).collect::<Option<_>>())
        .ok_or_else(|| serde::de::Error::custom("a file is its name, its size and its checksum"))
}

pub fn all() -> Vec<Model> {
    serde_json::from_str(LIST).expect("our own list")
}

pub fn named(id: &str) -> Result<Model> {
    let known = || {
        all()
            .into_iter()
            .map(|m| m.id)
            .collect::<Vec<_>>()
            .join(", ")
    };
    (all().into_iter().find(|m| m.id == id))
        .ok_or_else(|| format!("{id}: no such model. There are {}", known()))
}

impl Model {
    /// How much it takes, in bytes.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.1).sum()
    }

    fn root(&self, home: &Home) -> PathBuf {
        home.models_dir().join(&self.dir)
    }

    /// The folder Hugging Face's own cache gives its repo.
    fn cache(&self, home: &Home) -> Option<PathBuf> {
        let repo = self.repo.as_ref()?.replace('/', "--");
        Some(self.root(home).join(format!("models--{repo}")))
    }

    /// Where its first file is, when all of them are here and as big as they should be.
    pub fn path(&self, home: &Home) -> Option<PathBuf> {
        let whole = |dir: &Path| {
            let fits = |f: &Listed| fs::metadata(dir.join(&f.0)).is_ok_and(|m| m.len() == f.1);
            (self.files.iter().all(fits)).then(|| dir.join(&self.files[0].0))
        };
        let Some(cache) = self.cache(home) else {
            return whole(&self.root(home));
        };
        let kept = fs::read_dir(cache.join("snapshots")).ok()?;
        kept.flatten().find_map(|e| whole(&e.path()))
    }

    /// Fetches it, and checks that it came whole (python/models.py).
    /// `on` hears how far it is, 0 to 1.
    pub fn get(
        &self,
        home: &Home,
        stop: Option<Arc<AtomicBool>>,
        mut on: impl FnMut(f64),
    ) -> Result<()> {
        if self.path(home).is_some() {
            return Ok(());
        }
        let of = [home.whisper_python(), home.voice_python()];
        let python = (of.into_iter().find(|p| p.exists()))
            .ok_or("The tools are not installed yet: run aftercast setup")?;
        let log = home.logs_dir().join("models.log");
        let failed = |e: std::io::Error| format!("fetching {}: {e}", self.name);
        fs::create_dir_all(home.logs_dir()).map_err(failed)?;
        let mut child = Command::new(python)
            .arg(tool::write_helpers(home)?.join("models.py"))
            .arg("--models")
            .arg(home.models_dir())
            .args(["--get", &self.id])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(&log).map_err(failed)?)
            .spawn()
            .map_err(failed)?;
        let watch = tool::watch(stop.clone(), &child);
        let out = BufReader::new(child.stdout.take().expect("piped"));
        for line in out.lines().map_while(std::result::Result::ok) {
            if let Some(f) = line.strip_prefix("progress ") {
                on(f.trim().parse().unwrap_or(0.0));
            }
        }
        let ended = child.wait().map_err(failed)?;
        drop(watch);
        if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
            return Err(tool::STOPPED.into());
        }
        if !ended.success() || self.path(home).is_none() {
            let said = fs::read_to_string(&log).unwrap_or_default();
            let why = said.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("");
            return Err(format!("{} could not be fetched: {why}", self.name));
        }
        Ok(())
    }

    /// Takes it off this computer. It is fetched again when it is asked for.
    pub fn remove(&self, home: &Home) -> Result<()> {
        let gone = |p: &Path, r: std::io::Result<()>| match r {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {e}", p.display()))
            }
            _ => Ok(()),
        };
        if let Some(cache) = self.cache(home) {
            return gone(&cache, fs::remove_dir_all(&cache));
        }
        for f in &self.files {
            let p = self.root(home).join(&f.0);
            gone(&p, fs::remove_file(&p))?;
        }
        Ok(())
    }
}

/// Asks a helper that hears or sees with model `id`, fetched first when it is not here: the
/// question goes to it in a file, and the answer comes back in one.
pub(crate) fn ask<T: DeserializeOwned, const N: usize>(
    ctx: &mut Ctx,
    (id, label, script): (&str, &str, &str),
    args: [OsString; N],
    tasks: &serde_json::Value,
) -> Result<T> {
    let model = named(id)?;
    if model.path(&ctx.home).is_none() {
        ctx.begin_task("fetching", ctx.derived("logs/models.log"));
        let (home, stop) = (ctx.home.clone(), ctx.stop.clone());
        let got = ctx.part(0.0, 0.3, |ctx| {
            model.get(&home, stop, |f| ctx.set_progress(f))
        });
        ctx.end();
        got?;
    }
    let asked = ctx.derived(&format!("{id}.tasks.json"));
    let out = ctx.derived(&format!("{id}.out.json"));
    write_json(&asked, tasks)?;
    let mut all: Vec<OsString> = vec![tool::write_helpers(&ctx.home)?.join(script).into()];
    all.extend(args);
    all.extend(["--tasks".into(), asked.clone().into()]);
    all.extend(["--out".into(), out.clone().into()]);
    let python = ctx.home.python(&ctx.config.paths.python);
    ctx.begin_task(label, ctx.derived(&format!("logs/{id}.log")));
    let done = tool::run_lines(ctx, &python.to_string_lossy(), all, |line| {
        let f = line.strip_prefix("progress ").map(|f| f.trim().parse());
        if let Some(Ok(f)) = f {
            ctx.set_progress(f);
        }
    });
    ctx.end();
    let answer = done.and_then(|()| read_json(&out));
    let _ = fs::remove_file(&asked);
    let _ = fs::remove_file(&out);
    answer
}

#[test]
fn a_model_is_here_when_all_of_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let home = Home::new(tmp.path());
    let put = |p: PathBuf, size: u64| {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::File::create(p).unwrap().set_len(size).unwrap();
    };
    for id in ["studio", "screen"] {
        let m = named(id).unwrap();
        assert!(m.path(&home).is_none());
        let dir = match m.cache(&home) {
            Some(c) => c.join("snapshots/abc"),
            None => m.root(&home),
        };
        for (i, f) in m.files.iter().enumerate() {
            put(dir.join(&f.0), f.1 - 1);
            assert!(m.path(&home).is_none(), "{id}: not all of it, or cut short");
            put(dir.join(&f.0), f.1);
            assert_eq!(m.path(&home).is_some(), i + 1 == m.files.len());
        }
        m.remove(&home).unwrap();
        assert!(m.path(&home).is_none());
        m.remove(&home).unwrap();
    }
    assert!(named("nothing").unwrap_err().contains("studio"));
}
