//! The OBS program: started unseen, its window shown and hidden.

use std::path::Path;

use ac_core::Home;

/// `[obs] launch`: starts OBS when its WebSocket is on this computer and it is not running.
/// Unseen: its window shows from the app, or from its icon in the tray. Never in safe mode
/// (OBS asks after a crash and waits), and detached: Ctrl+C in aftercast's terminal does not
/// reach it, and its keeper closes it when no aftercast is left. The connection retries on its
/// own until OBS is up.
pub(crate) fn launch(home: &Home, config_path: &Path, config: &ac_core::config::Obs) {
    if config.launch
        && is_local(&config.url)
        && !running()
        && let Err(e) = open(home, config_path, config)
    {
        tracing::warn!("{e}");
    }
}

/// Starts OBS because somebody asked for it, whatever `[obs] launch` says; or why it cannot
/// be, in words for them.
pub(crate) fn open_obs(
    home: &Home,
    config_path: &Path,
    config: &ac_core::config::Obs,
) -> Result<(), String> {
    if !is_local(&config.url) {
        return Err(format!(
            "OBS is on another computer ({}). Open it there.",
            config.url
        ));
    }
    if running() {
        show_obs(config, true);
        return Err(
            "OBS is open already, but does not answer. If it has just opened, give it a moment. \
             Else, in OBS: Tools, WebSocket Server Settings, turn the server on."
                .into(),
        );
    }
    open(home, config_path, config)
}

fn open(home: &Home, config_path: &Path, config: &ac_core::config::Obs) -> Result<(), String> {
    let pid = spawn(&config.path)?;
    super::keeper::start(home, config_path, Some(pid));
    Ok(())
}

fn spawn(path: &Path) -> Result<u32, String> {
    let exe = exe(path)
        .ok_or("OBS was not found on this computer. Install it, or say where it is in Settings.")?;
    let mut cmd = std::process::Command::new(&exe);
    // OBS finds its own files from the folder it starts in.
    if let Some(dir) = exe.parent().filter(|d| !d.as_os_str().is_empty()) {
        cmd.current_dir(dir);
    }
    cmd.args(["--disable-shutdown-check", "--minimize-to-tray"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let obs = cmd
        .spawn()
        .map_err(|e| format!("OBS could not be opened ({}): {e}", exe.display()))?;
    tracing::info!("started OBS: {}", exe.display());
    Ok(obs.id())
}

/// Shows or hides the window of OBS; whether it has one.
pub(crate) fn show_obs(config: &ac_core::config::Obs, on: bool) -> bool {
    ac_capture::obs_window::show(exe(&config.path).as_deref(), on)
}

/// Whether the window of OBS shows; `None` while it has none.
pub(crate) fn obs_shown(config: &ac_core::config::Obs) -> Option<bool> {
    ac_capture::obs_window::shown(exe(&config.path).as_deref())
}

/// Whether OBS is on this computer.
pub(crate) fn has_obs(config: &ac_core::config::Obs) -> bool {
    exe(&config.path).is_some_and(|p| p.is_file())
}

/// The WebSocket is on this computer, so OBS would be too.
pub(super) fn is_local(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or(url);
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|h| {
        host.strip_prefix(h)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
    })
}

pub(crate) fn running() -> bool {
    #[cfg(windows)]
    let out = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq obs64.exe", "/NH"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("obs64.exe"));
    #[cfg(not(windows))]
    let out = std::process::Command::new("pgrep")
        .args(["-x", "obs"])
        .status()
        .map(|s| s.success());
    // Cannot tell: better not to start a second OBS (it would ask about the first).
    out.unwrap_or(true)
}

pub(super) fn exe(path: &std::path::Path) -> Option<std::path::PathBuf> {
    if !path.as_os_str().is_empty() {
        return Some(path.to_path_buf());
    }
    #[cfg(windows)]
    {
        ["ProgramFiles", "ProgramW6432"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|dir| std::path::Path::new(&dir).join(r"obs-studio\bin\64bit\obs64.exe"))
            .find(|p| p.is_file())
    }
    #[cfg(not(windows))]
    Some("obs".into())
}
