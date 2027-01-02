//! Running external tools: the full command line goes to the stage log, stderr is appended
//! to it, and ffmpeg's `-progress` output drives the progress bar.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use ac_core::Home;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{Ctx, Result};

const HELPERS: [(&str, &str); 13] = [
    ("models.json", crate::models::LIST),
    ("models.py", include_str!("../../../python/models.py")),
    (
        "transcribe.py",
        include_str!("../../../python/transcribe.py"),
    ),
    ("ocr.py", include_str!("../../../python/ocr.py")),
    ("embed.py", include_str!("../../../python/embed.py")),
    ("correct.py", include_str!("../../../python/correct.py")),
    ("captions.py", include_str!("../../../python/captions.py")),
    ("voice.py", include_str!("../../../python/voice.py")),
    ("who.py", include_str!("../../../python/who.py")),
    ("sounds.py", include_str!("../../../python/sounds.py")),
    ("clean.py", include_str!("../../../python/clean.py")),
    ("assets.py", include_str!("../../../python/assets.py")),
    ("motion.py", include_str!("../../../python/motion.py")),
];

/// The error of a tool that was ended because the run was asked to stop.
pub const STOPPED: &str = "stopped";

/// Ends the tool when the run is asked to stop ([`Ctx::stop`]), until dropped.
pub(crate) struct Watch(Arc<AtomicBool>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn watch(stop: Option<Arc<AtomicBool>>, child: &Child) -> Option<Watch> {
    let stop = stop?;
    let over = Arc::new(AtomicBool::new(false));
    let (done, pid) = (Arc::clone(&over), child.id());
    std::thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            if stop.load(Ordering::Relaxed) {
                // With what it started: a Python helper runs ffmpeg and model loaders.
                let mut kill = if cfg!(windows) {
                    let mut c = Command::new("taskkill");
                    c.args(["/T", "/F", "/PID", &pid.to_string()]);
                    c
                } else {
                    let mut c = Command::new("kill");
                    c.arg(pid.to_string());
                    c
                };
                let _ = kill.stdout(Stdio::null()).stderr(Stdio::null()).status();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    Some(Watch(over))
}

/// Writes the bundled Python helpers to `<home>/state` and returns that folder.
pub fn write_helpers(home: &Home) -> Result<PathBuf> {
    let dir = home.join("state");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, text) in HELPERS {
        let path = dir.join(name);
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(dir)
}

/// Runs `program` and returns its stdout; stderr goes to the stage log.
pub fn run<I, S>(ctx: &Ctx, program: &str, args: I) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut cmd = Command::new(program);
    cmd.args(args);
    let child = spawn_logged(ctx, &mut cmd)?;
    let _watch = watch(ctx.stop.clone(), &child);
    let output = child
        .wait_with_output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !output.status.success() && ctx.stopping() {
        return Err(STOPPED.into());
    }
    if !output.status.success() {
        return Err(format!("{program} exited with {}", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs `program`, calling `on_line` for each stdout line as it arrives.
pub fn run_lines<I, S>(ctx: &Ctx, program: &str, args: I, on_line: impl FnMut(&str)) -> Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_lines_in(ctx, None, program, args, on_line)
}

/// [`run_lines`] with `dir` as the program's working folder.
pub fn run_lines_in<I, S>(
    ctx: &Ctx,
    dir: Option<&Path>,
    program: &str,
    args: I,
    mut on_line: impl FnMut(&str),
) -> Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut cmd = Command::new(program);
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    cmd.args(args);
    let mut child = spawn_logged(ctx, &mut cmd)?;
    let _watch = watch(ctx.stop.clone(), &child);
    let stdout = child.stdout.take().expect("piped stdout");
    for line in BufReader::new(stdout)
        .lines()
        .map_while(std::result::Result::ok)
    {
        on_line(&line);
    }
    let status = child.wait().map_err(|e| format!("{program}: {e}"))?;
    if !status.success() && ctx.stopping() {
        return Err(STOPPED.into());
    }
    if !status.success() {
        let log = fs::read_to_string(ctx.log_file()).unwrap_or_default();
        let last = log
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Err(format!("{program} exited with {status}: {last}"));
    }
    Ok(())
}

/// Runs ffmpeg with `-progress pipe:1`, reporting progress against `total_s` seconds of
/// output (none with 0). Returns the stderr text written during this call (for filters like
/// `silencedetect` that report there).
pub fn ffmpeg<I, S>(ctx: &mut Ctx, args: I, total_s: f64) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    ffmpeg_in(ctx, None, args, total_s)
}

/// [`ffmpeg`] run in `dir`, so filter arguments can name files there without escaping.
pub fn ffmpeg_in<I, S>(ctx: &mut Ctx, dir: Option<&Path>, args: I, total_s: f64) -> Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    note_version(ctx, "ffmpeg");
    let log = ctx.log_file();
    let before = fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
    let mut cmd = Command::new("ffmpeg");
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    cmd.args(["-hide_banner", "-nostats", "-y", "-progress", "pipe:1"]);
    cmd.args(args);
    let mut child = spawn_logged(ctx, &mut cmd)?;
    let _watch = watch(ctx.stop.clone(), &child);
    let stdout = child.stdout.take().expect("piped stdout");
    for line in BufReader::new(stdout)
        .lines()
        .map_while(std::result::Result::ok)
    {
        if let Some(us) = line.strip_prefix("out_time_us=")
            && let Ok(us) = us.trim().parse::<f64>()
            && total_s > 0.0
        {
            ctx.set_progress(us / 1e6 / total_s);
        }
    }
    let status = child.wait().map_err(|e| format!("ffmpeg: {e}"))?;
    if !status.success() && ctx.stopping() {
        return Err(STOPPED.into());
    }
    let text = fs::read(&log).unwrap_or_default();
    let stderr = String::from_utf8_lossy(&text[(before as usize).min(text.len())..]).into_owned();
    if !status.success() {
        let last = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Err(format!("ffmpeg exited with {status}: {last}"));
    }
    // One of unknown length is a step of something longer, whose bar is not full yet.
    if total_s > 0.0 {
        ctx.set_progress(1.0);
    }
    Ok(stderr)
}

/// Runs an ffmpeg for each of `jobs` (arguments without the output, and the file to make),
/// `at_once` at a time. A file is put in place only when whole; the first failure ends all.
pub fn ffmpeg_many(
    ctx: &mut Ctx,
    jobs: Vec<(Vec<OsString>, PathBuf)>,
    at_once: usize,
) -> Result<()> {
    note_version(ctx, "ffmpeg");
    let total = jobs.len();
    let mut jobs = jobs.into_iter();
    let mut running = Vec::new();
    let mut done = 0;
    let mut failed = None;
    loop {
        while failed.is_none() && !ctx.stopping() && running.len() < at_once {
            let Some((args, out)) = jobs.next() else {
                break;
            };
            let mut name = out.file_name().unwrap_or_default().to_owned();
            name.push(".part.");
            name.push(out.extension().unwrap_or_default());
            let part = out.with_file_name(name);
            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-hide_banner", "-nostats", "-y"])
                .args(args)
                .arg(&part);
            match spawn_logged(ctx, &mut cmd) {
                Ok(child) => {
                    let watched = watch(ctx.stop.clone(), &child);
                    running.push((child, watched, part, out));
                }
                Err(e) => failed = Some(e),
            }
        }
        if running.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut i = 0;
        while i < running.len() {
            if failed.is_some() {
                let _ = running[i].0.kill();
            } else if matches!(running[i].0.try_wait(), Ok(None)) {
                i += 1;
                continue;
            }
            let (mut child, watched, part, out) = running.swap_remove(i);
            let status = child.wait();
            drop(watched);
            if failed.is_none() && status.is_ok_and(|s| s.success()) {
                if let Err(e) = fs::rename(&part, &out) {
                    failed = Some(format!("{}: {e}", out.display()));
                }
                done += 1;
                ctx.set_progress(done as f64 / total as f64);
            } else {
                let _ = fs::remove_file(&part);
                if failed.is_none() {
                    let log = fs::read_to_string(ctx.log_file()).unwrap_or_default();
                    let last = log.lines().rev().find(|l| !l.trim().is_empty());
                    failed = Some(format!("ffmpeg failed: {}", last.unwrap_or("")));
                }
            }
        }
    }
    if ctx.stopping() {
        return Err(STOPPED.into());
    }
    failed.map_or(Ok(()), Err)
}

fn spawn_logged(ctx: &Ctx, cmd: &mut Command) -> Result<std::process::Child> {
    spawn_fed(ctx, cmd, Stdio::null())
}

/// Runs `from` with what it writes fed to `to`, until `to` is done. `to` may stop reading
/// early (a download wanted only in part): `from` is ended then, and that is no failure.
pub fn pipe(ctx: &Ctx, from: &mut Command, to: &mut Command) -> Result<()> {
    let mut a = spawn_logged(ctx, from)?;
    let _stop_a = watch(ctx.stop.clone(), &a);
    let fed = a.stdout.take().expect("piped stdout");
    let name = to.get_program().to_string_lossy().into_owned();
    let mut b = spawn_fed(ctx, to, Stdio::from(fed))?;
    let _stop_b = watch(ctx.stop.clone(), &b);
    let status = b.wait().map_err(|e| format!("{name}: {e}"));
    let _ = a.kill();
    let _ = a.wait();
    if ctx.stopping() {
        return Err(STOPPED.into());
    }
    if !status?.success() {
        let log = fs::read_to_string(ctx.log_file()).unwrap_or_default();
        let last = log.lines().rev().find(|l| !l.trim().is_empty());
        return Err(format!("{name} failed: {}", last.unwrap_or("")));
    }
    Ok(())
}

fn spawn_fed(ctx: &Ctx, cmd: &mut Command, stdin: Stdio) -> Result<std::process::Child> {
    let log_path = ctx.log_file();
    // A project that has run nothing yet has no log folder.
    if let Some(dir) = log_path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| format!("{}: {e}", log_path.display()))?;
    let line = command_line(cmd);
    tracing::info!("{line}");
    let _ = writeln!(log, "$ {line}");
    let _ = log.flush();
    let program = cmd.get_program().to_string_lossy().into_owned();
    cmd.envs(ctx.env.iter().map(|(k, v)| (k, v)))
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("{program} not found on PATH (aftercast doctor checks the tools)")
            } else {
                format!("{program}: {e}")
            }
        })
}

/// The command as one shell-like line, for logs and `meta.json`.
pub fn command_line(cmd: &Command) -> String {
    std::iter::once(cmd.get_program())
        .chain(cmd.get_args())
        .map(quote)
        .collect::<Vec<_>>()
        .join(" ")
}

fn quote(arg: &OsStr) -> String {
    let s = arg.to_string_lossy();
    if s.is_empty() || s.contains([' ', '"', '\'']) {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.into_owned()
    }
}

/// Records the first line of `<tool> -version` for `.stages.json`.
pub fn note_version(ctx: &mut Ctx, tool: &str) {
    if ctx.has_tool(tool) {
        return;
    }
    if let Ok(out) = Command::new(tool).arg("-version").output() {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(first) = text.lines().next() {
            ctx.note_tool(tool, first.trim().to_owned());
        }
    }
}

/// `ffprobe` JSON for `path`.
pub fn probe(ctx: &Ctx, path: &Path) -> Result<serde_json::Value> {
    let out = run(
        ctx,
        "ffprobe",
        [
            OsStr::new("-v"),
            OsStr::new("error"),
            OsStr::new("-print_format"),
            OsStr::new("json"),
            OsStr::new("-show_format"),
            OsStr::new("-show_streams"),
            path.as_os_str(),
        ],
    )?;
    serde_json::from_str(&out).map_err(|e| format!("ffprobe output for {}: {e}", path.display()))
}
