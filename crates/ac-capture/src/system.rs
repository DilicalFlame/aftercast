//! Facts about this computer that overlays show.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// When this computer started, as Unix milliseconds (read once, so the value does not wobble).
/// `None` where it cannot be told (macOS).
pub fn boot_unix_ms() -> Option<i64> {
    static BOOT: OnceLock<Option<i64>> = OnceLock::new();
    *BOOT.get_or_init(|| {
        let up_ms = uptime_ms()?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis() as i64;
        Some(now - up_ms as i64)
    })
}

#[cfg(windows)]
fn uptime_ms() -> Option<u64> {
    // SAFETY: no arguments, no pointers.
    Some(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() })
}

#[cfg(target_os = "linux")]
fn uptime_ms() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/uptime").ok()?;
    let secs: f64 = text.split_whitespace().next()?.parse().ok()?;
    Some((secs * 1000.0) as u64)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn uptime_ms() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_computer_started_in_the_past() {
        if let Some(boot) = super::boot_unix_ms() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;
            assert!(boot < now && now - boot < 400 * 24 * 3600 * 1000, "{boot}");
        }
    }
}
