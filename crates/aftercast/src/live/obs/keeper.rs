//! The keeper of OBS: a small program of its own that outlives aftercast, also when that crashes.
//! Once no aftercast is left it puts back what was changed in OBS, and closes the OBS that
//! aftercast opened. A stream or a recording is waited for.

use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ac_capture::obs_window;
use ac_core::{Config, Home};

/// The programs that want OBS for as long as they run. Any other session has the port.
const USERS: [&str; 2] = ["aftercast-app.exe", "aftercast-tui.exe"];
const EVERY: Duration = Duration::from_secs(2);
/// So many looks in a row without any: one session may only make place for the next.
const ALONE: u32 = 3;

/// Where what has to be put back in OBS is kept.
pub(crate) fn left(home: &Home) -> std::path::PathBuf {
    home.join("state/obs-left.json")
}

/// Starts it: for the OBS that is process `ours`, or only to put things back.
pub(crate) fn start(home: &Home, config: &Path, ours: Option<u32>) {
    if !cfg!(windows) {
        return;
    }
    let run = || -> std::io::Result<()> {
        let mut cmd = Command::new(crate::cli_exe()?);
        cmd.arg("--home").arg(home.root());
        cmd.arg("--config").arg(config).arg("keep-obs");
        cmd.args(ours.map(|pid| pid.to_string()));
        cmd.current_dir(std::env::temp_dir()); // a folder in use cannot be moved
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        }
        cmd.spawn().map(|_| ())
    };
    if let Err(e) = run() {
        tracing::warn!("the keeper of OBS could not start: {e}");
    }
}

/// `aftercast keep-obs`.
pub(crate) async fn run(home: &Home, config_path: &Path, ours: Option<u32>) {
    // One is enough to put things back.
    let _one = if ours.is_none() {
        match std::fs::File::create(home.join("state/obs-keeper.lock")) {
            Ok(lock) if lock.try_lock().is_ok() => Some(lock),
            _ => return,
        }
    } else {
        None
    };
    let there = || match ours {
        Some(pid) => obs_window::program(pid).is_some_and(|p| {
            p.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("obs64.exe"))
        }),
        None => left(home).exists() && super::running(),
    };
    let mut alone = 0;
    loop {
        tokio::time::sleep(EVERY).await;
        let Ok(config) = Config::load(config_path) else {
            continue;
        };
        if used(config.overlay.port) {
            alone = 0;
            continue;
        }
        if !there() {
            return;
        }
        alone += 1;
        if alone < ALONE {
            continue;
        }
        // One that does not answer stays open: it may be recording.
        if !rest(home, &config).await.unwrap_or(false) {
            continue;
        }
        let Some(pid) = ours else { return };
        if used(config.overlay.port) || !obs_window::close(pid) {
            continue;
        }
        let asked = Instant::now();
        while there() && asked.elapsed() < Duration::from_secs(30) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        if !there() {
            // Opened again in this moment: it found an OBS that was on its way out.
            if used(config.overlay.port) {
                super::launch(home, config_path, &config.obs);
            }
            return;
        }
    }
}

/// Whether an aftercast is there that wants OBS: the app, the terminal app or a session.
fn used(port: u16) -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    let app = exe
        .parent()
        .is_none_or(|folder| obs_window::any_runs(folder, &USERS));
    app || TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_err()
}

async fn rest(home: &Home, config: &Config) -> Result<bool, String> {
    let password = crate::secret::resolve(&config.obs.password).map_err(|e| e.to_string())?;
    let target = ac_obs::Target::parse(&config.obs.url, password)?;
    let delay = crate::live::obs_delay(home, config);
    ac_obs::at_rest(&target, &left(home), &delay).await
}
