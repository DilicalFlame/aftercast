//! The exports asked for, of every project: one list in the home folder, which the app and
//! `aftercast jobs` both read and change. What makes them is `editor::queue`.

use std::path::{Path, PathBuf};

use ac_core::Home;
use ac_render::export::Ask;
use serde::{Deserialize, Serialize};

type Res<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Waiting,
    Running,
    /// It waits until it is told to go on.
    Paused,
    Done,
    Failed,
    Stopped,
}

impl State {
    /// Whether there is still something to do.
    pub fn open(self) -> bool {
        matches!(self, Self::Waiting | Self::Running | Self::Paused)
    }
}

/// One video exported as one preset.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub id: u64,
    /// The name of its project's folder, and the title it had.
    pub project: String,
    pub title: String,
    /// Which of its videos.
    pub video: String,
    pub ask: Ask,
    /// The preset by its name.
    pub preset: String,
    /// Sound alone: it is made beside the pictures.
    pub light: bool,
    pub state: State,
    pub fraction: f64,
    /// Why it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The app was closed in the middle of it: it began again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    /// What was made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    last: u64,
    /// Nothing new begins.
    pub paused: bool,
    /// The computer is switched off when the last one ends.
    pub then_off: bool,
    /// When it will be, in seconds since 1970: nobody said no yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off_at: Option<u64>,
    pub jobs: Vec<Job>,
}

/// Jobs that ended are kept until there are so many.
const KEPT: usize = 40;

fn path(home: &Home) -> PathBuf {
    home.join("state/jobs.json")
}

pub fn read(home: &Home) -> List {
    let text = std::fs::read(path(home)).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

/// Changes the list: one at a time, whichever program it is.
pub fn change<T>(home: &Home, work: impl FnOnce(&mut List) -> T) -> Res<T> {
    let dir = home.join("state");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let lock = std::fs::File::create(dir.join("jobs.lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let was = read(home);
    let mut list = was.clone();
    let out = work(&mut list);
    let ended = list.jobs.iter().filter(|j| !j.state.open()).count();
    let mut old = ended.saturating_sub(KEPT);
    list.jobs.retain(|j| {
        let drop = old > 0 && !j.state.open();
        old -= usize::from(drop);
        !drop
    });
    if list != was {
        let text = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
        ac_core::write_atomic(&path(home), &text).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

impl List {
    /// Puts `job` at the end, unless the same is waiting already; its number.
    pub fn add(&mut self, job: Job) -> u64 {
        let same = |j: &&Job| {
            j.state.open() && (&j.project, &j.video, &j.ask) == (&job.project, &job.video, &job.ask)
        };
        if let Some(j) = self.jobs.iter().find(same) {
            return j.id;
        }
        self.last += 1;
        let id = self.last;
        self.off_at = None;
        self.jobs.push(Job { id, ..job });
        id
    }

    pub fn add_all(&mut self, all: Vec<Job>) {
        for j in all {
            self.add(j);
        }
    }

    /// Those that wait for their turn.
    pub fn waiting(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| j.state == State::Waiting)
    }

    /// What the owner does with one of them, or with the whole list (`id` 0).
    pub fn act(&mut self, id: u64, what: Act) -> Res<()> {
        if id == 0 {
            match what {
                Act::Pause => self.paused = true,
                Act::Go => self.paused = false,
                Act::Stop => {
                    for j in self.jobs.iter_mut().filter(|j| j.state.open()) {
                        j.state = State::Stopped;
                    }
                }
                Act::Clear => self.jobs.retain(|j| j.state.open()),
                Act::Off(on) => (self.then_off, self.off_at) = (on, None),
                Act::Before(_) => return Err("which job?".into()),
            }
            return Ok(());
        }
        let at = (self.jobs.iter().position(|j| j.id == id))
            .ok_or_else(|| format!("There is no job {id}"))?;
        let job = &mut self.jobs[at];
        match what {
            Act::Pause if job.state.open() => job.state = State::Paused,
            Act::Stop if job.state.open() => job.state = State::Stopped,
            Act::Go if !matches!(job.state, State::Waiting | State::Running) => {
                (job.state, job.error, job.fraction) = (State::Waiting, None, 0.0);
                self.off_at = None;
            }
            Act::Clear if !job.state.open() => drop(self.jobs.remove(at)),
            Act::Before(other) => {
                let job = self.jobs.remove(at);
                let to = self.jobs.iter().position(|j| j.id == other);
                self.jobs.insert(to.unwrap_or(self.jobs.len()), job);
            }
            _ => {}
        }
        Ok(())
    }

    /// After a program that made them was closed: what it was at begins again.
    pub fn recover(&mut self, light: bool) {
        let was = |j: &&mut Job| j.state == State::Running && j.light == light;
        for j in self.jobs.iter_mut().filter(was) {
            j.again = j.fraction > 0.0;
            (j.state, j.fraction) = (State::Waiting, 0.0);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    Pause,
    Go,
    Stop,
    /// Out of the list, when it ended.
    Clear,
    /// In front of this one; of none, the last.
    Before(u64),
    /// Whether the computer is switched off when the last one ends.
    Off(bool),
}

/// A job for video `video` of the project in `dir`.
pub fn job(home: &Home, dir: &Path, video: &str, ask: Ask) -> Res<Job> {
    let session = ac_core::session::Session::open(dir).map_err(|e| e.to_string())?;
    let plan = ac_render::export::Plan::new(home, ask.clone(), Vec::new())?;
    Ok(Job {
        light: plan.sound_only(),
        project: session.name(),
        title: (session.meta.title_at_start.clone()).unwrap_or_else(|| session.name()),
        video: video.to_owned(),
        preset: match (&ask.frame, &ask.tracks) {
            (true, _) => "One picture".into(),
            (_, true) => "Each track".into(),
            _ => plan.preset.name,
        },
        ask,
        ..Job::default()
    })
}

/// The list for a terminal.
pub fn told(list: &List) -> String {
    let mut out = String::new();
    for j in &list.jobs {
        let state = match j.state {
            State::Running => format!("{:.0}%", j.fraction * 100.0),
            s => format!("{s:?}").to_lowercase(),
        };
        let video = match j.video.as_str() {
            ac_render::FULL => String::new(),
            v => format!(", video {v}"),
        };
        let again = if j.again { ", began again" } else { "" };
        out += &format!(
            "{:<4} {state:<8} {}{video}, {}{again}\n",
            j.id, j.title, j.preset
        );
        if let Some(e) = &j.error {
            out += &format!("     {}\n", e.lines().next().unwrap_or_default());
        }
    }
    if out.is_empty() {
        out += "nothing to export\n";
    }
    if list.paused {
        out += "the list is paused: `aftercast jobs go`\n";
    }
    if list.then_off {
        out += "the computer is switched off when the last one ends\n";
    }
    out
}

/// `aftercast jobs`.
pub fn run(home: &Home, config_path: &Path, action: Option<crate::cli::JobsAction>) -> Res<()> {
    use crate::cli::JobsAction as A;
    let act = |id: Option<u64>, what| change(home, |l| l.act(id.unwrap_or(0), what))?;
    match action {
        None => {}
        Some(A::Add {
            projects,
            preset,
            video,
        }) => {
            let config = ac_core::Config::load(config_path).map_err(|e| e.to_string())?;
            let video = video.as_deref().unwrap_or(ac_render::FULL);
            let mut all = Vec::new();
            for p in &projects {
                let dir = crate::session_dir(home, &config, Some(p)).map_err(|e| e.to_string())?;
                for preset in &preset {
                    let ask = Ask {
                        preset: preset.clone(),
                        ..Ask::default()
                    };
                    all.push(job(home, &dir, video, ask)?);
                }
            }
            change(home, |l| l.add_all(all))?;
            println!("The app makes them when it is open, or `aftercast jobs run` here.");
        }
        Some(A::Run) => {
            let mut was = String::new();
            crate::editor::run_all(home, config_path, |l| {
                let now = told(l);
                if now != was {
                    println!("{now}");
                    was = now;
                }
            });
            return Ok(());
        }
        Some(A::Pause { id }) => act(id, Act::Pause)?,
        Some(A::Go { id }) => act(id, Act::Go)?,
        Some(A::Stop { id }) => act(id, Act::Stop)?,
        Some(A::Move { id, before }) => act(Some(id), Act::Before(before.unwrap_or(0)))?,
        Some(A::Clear) => act(None, Act::Clear)?,
        Some(A::Off { no }) => act(None, Act::Off(!no))?,
    }
    print!("{}", told(&read(home)));
    Ok(())
}

#[test]
fn a_list_is_kept_reordered_and_goes_on_after_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let home = Home::new(dir.path().to_owned());
    let of = |project: &str| Job {
        project: project.into(),
        ..Job::default()
    };
    let ids = change(&home, |l| ["a", "b", "c"].map(|p| l.add(of(p)))).unwrap();
    assert_eq!(ids, [1, 2, 3]);
    // The same one twice is one.
    assert_eq!(change(&home, |l| l.add(of("b"))).unwrap(), 2);
    change(&home, |l| {
        l.act(3, Act::Before(1)).unwrap();
        l.act(2, Act::Pause).unwrap();
        (l.jobs[0].state, l.jobs[0].fraction) = (State::Running, 0.4);
    })
    .unwrap();
    change(&home, |l| l.recover(false)).unwrap();
    let list = read(&home);
    let waits: Vec<&str> = list.waiting().map(|j| j.project.as_str()).collect();
    assert_eq!(waits, ["c", "a"]);
    assert!(list.jobs[0].again);
    change(&home, |l| {
        l.act(2, Act::Go).unwrap();
        l.act(0, Act::Stop).unwrap();
        l.act(0, Act::Clear).unwrap();
    })
    .unwrap();
    assert!(read(&home).jobs.is_empty());
}
