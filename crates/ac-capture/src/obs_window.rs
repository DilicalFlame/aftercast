//! The window of OBS on this computer. OBS runs unseen; shown and hidden by OBS itself, as if
//! its icon in the tray was pressed, so it stays the same OBS and knows where its window was.

use std::path::Path;

/// Whether the window of OBS shows; `None` without an OBS that has one yet.
#[cfg(windows)]
pub fn shown(exe: Option<&Path>) -> Option<bool> {
    find(exe).map(|w| w.shown())
}

/// Shows or hides the window of OBS. Whether there is one.
#[cfg(windows)]
pub fn show(exe: Option<&Path>, on: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    /// What Qt's tray icon tells its own window, and "it was chosen" in it.
    const TRAY: u32 = wm::WM_APP + 101;
    const SELECTED: isize = 0x400;
    let Some(w) = find(exe) else {
        return false;
    };
    if w.shown() == on {
        return true;
    }
    // SAFETY: window handles are only looked up by the system, which refuses those that are gone.
    unsafe {
        // OBS may come to the front: the press was in our window.
        wm::AllowSetForegroundWindow(w.pid);
        let hidden = wm::IsWindowVisible(w.main) == 0;
        match w.tray {
            Some(tray) if hidden || !on => {
                wm::PostMessageW(tray, TRAY, 0, SELECTED);
            }
            // Minimised, or its tray icon is switched off in OBS.
            _ => {
                wm::ShowWindowAsync(w.main, if on { wm::SW_RESTORE } else { wm::SW_MINIMIZE });
                if on {
                    wm::SetForegroundWindow(w.main);
                }
            }
        }
    }
    true
}

/// Asks the OBS that is process `pid` to close, as its own Exit does: it saves everything first.
/// Whether it has a window to ask.
#[cfg(windows)]
pub fn close(pid: u32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    let Some(w) = find(program(pid).as_deref()).filter(|w| w.pid == pid) else {
        return false;
    };
    // SAFETY: as in `show`.
    unsafe { wm::PostMessageW(w.main, wm::WM_CLOSE, 0, 0) != 0 }
}

/// Whether one of the programs `names` runs from `folder`.
#[cfg(windows)]
pub fn any_runs(folder: &Path, names: &[&str]) -> bool {
    use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
    let mut pids = [0u32; 4096];
    let mut bytes = 0;
    // SAFETY: writes at most the size it is given, and how much it wrote.
    let ok =
        unsafe { K32EnumProcesses(pids.as_mut_ptr(), size_of_val(&pids) as u32, &raw mut bytes) };
    // Cannot tell: as if it ran.
    ok == 0
        || pids[..bytes as usize / size_of::<u32>()]
            .iter()
            .filter_map(|pid| program(*pid))
            .any(|path| {
                let name = path.file_name().unwrap_or_default();
                path.parent() == Some(folder) && names.iter().any(|n| name.eq_ignore_ascii_case(n))
            })
}

#[cfg(windows)]
struct Window {
    pid: u32,
    main: windows_sys::Win32::Foundation::HWND,
    tray: Option<windows_sys::Win32::Foundation::HWND>,
}

#[cfg(windows)]
impl Window {
    fn shown(&self) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        // SAFETY: as in `show`.
        unsafe { IsWindowVisible(self.main) != 0 && IsIconic(self.main) == 0 }
    }
}

/// The OBS that runs from `exe`, else any.
#[cfg(windows)]
fn find(exe: Option<&Path>) -> Option<Window> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    unsafe extern "system" fn each(window: HWND, all: LPARAM) -> i32 {
        // SAFETY: `all` is the list below, which outlives the call of EnumWindows.
        unsafe { &mut *(all as *mut Vec<HWND>) }.push(window);
        1
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: calls `each` with the list before it returns.
    unsafe { wm::EnumWindows(Some(each), &raw mut all as LPARAM) };
    let text = |get: unsafe extern "system" fn(HWND, *mut u16, i32) -> i32, window| {
        let mut buf = [0u16; 256];
        // SAFETY: writes at most the length it is given.
        let n = unsafe { get(window, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0)])
    };
    let pid = |window| {
        let mut pid = 0;
        // SAFETY: writes one u32.
        unsafe { wm::GetWindowThreadProcessId(window, &raw mut pid) };
        pid
    };
    let mains: Vec<_> = all
        .iter()
        .filter(|w| {
            text(wm::GetClassNameW, **w).contains("QWindow") && main(&text(wm::GetWindowTextW, **w))
        })
        .filter_map(|w| {
            let path = program(pid(*w))?;
            let name = path.file_name()?.to_str()?;
            name.eq_ignore_ascii_case("obs64.exe").then_some((*w, path))
        })
        .collect();
    let same = |path: &Path| {
        exe.is_some_and(|exe| {
            let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
            plain(exe) == plain(path)
        })
    };
    let (main, _) = mains.iter().find(|m| same(&m.1)).or(mains.first())?;
    let pid_of = pid(*main);
    let tray = all.iter().find(|w| {
        pid(**w) == pid_of && text(wm::GetClassNameW, **w).contains("TrayIconMessageWindow")
    });
    Some(Window {
        pid: pid_of,
        main: *main,
        tray: tray.copied(),
    })
}

/// "OBS 33.0.3 - Profile: ...", not one of its questions ("OBS Studio Crash Detected").
#[cfg(any(windows, test))]
fn main(title: &str) -> bool {
    title
        .strip_prefix("OBS ")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// The program file of a process; `None` once it is gone.
#[cfg(windows)]
pub fn program(pid: u32) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading as th;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the handle is closed once, and at most `len` characters are written.
    let ok = unsafe {
        let process = th::OpenProcess(th::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = th::QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &raw mut len);
        CloseHandle(process);
        ok
    };
    (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]).into())
}

#[cfg(not(windows))]
pub fn shown(_: Option<&Path>) -> Option<bool> {
    None
}

#[cfg(not(windows))]
pub fn show(_: Option<&Path>, _: bool) -> bool {
    false
}

#[cfg(not(windows))]
pub fn close(_: u32) -> bool {
    false
}

#[cfg(not(windows))]
pub fn any_runs(_: &Path, _: &[&str]) -> bool {
    false
}

#[cfg(not(windows))]
pub fn program(_: u32) -> Option<std::path::PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_question_of_obs_is_not_its_window() {
        assert!(super::main("OBS 33.0.3 - Profile: Untitled - Scenes: IDD"));
        assert!(!super::main("OBS Studio Crash Detected"));
    }
}
