//! `aftercast move-home <to>`: renames the home folder and points everything that named the
//! old place at the new one: paths written inside the home (recordings, session files,
//! the config), `AFTERCAST_HOME` / `AFTERCAST_CONFIG`, and the PowerShell profile's shell hook.

use std::fs;
use std::path::{Path, PathBuf};

use ac_core::Home;
use regex::Regex;

use crate::error::{AppError, Result};

/// Text files past this size are media or logs nobody reads back for paths.
const MAX_TEXT: u64 = 64 << 20;

pub fn run(home: &Home, to: &Path) -> Result<u8> {
    let from = home.root().to_path_buf();
    if !from.is_dir() {
        return Err(AppError::Usage(format!("no home at {}", from.display())));
    }
    let to = if to.is_absolute() {
        to.to_path_buf()
    } else {
        // A bare name renames the folder in place: Streams -> Aftercast.
        from.parent().unwrap_or(Path::new("")).join(to)
    };
    if to.exists() {
        return Err(AppError::Usage(format!("{} already exists", to.display())));
    }
    fs::rename(&from, &to).map_err(|e| {
        AppError::Usage(format!(
            "cannot rename {} to {}: {e}\n\
             Close what has a file open in it (aftercast, OBS recording, the editor, a \
             terminal inside it) and run this again. Both must be on the same drive.",
            from.display(),
            to.display()
        ))
    })?;
    println!("moved      {} -> {}", from.display(), to.display());

    let swap = Swap::new(&from, &to);
    let mut files = 0;
    rewrite_tree(&to, &swap, &mut files);
    println!("rewrote    {files} files inside the home that named the old path");

    for name in [ac_core::home::HOME_ENV, "AFTERCAST_CONFIG"] {
        let Some(value) = std::env::var_os(name) else {
            continue;
        };
        let value = value.to_string_lossy();
        let new = swap.apply(&value);
        if new != value && set_user_env(name, &new) {
            println!("set        {name}={new}  (open a new terminal to pick it up)");
        }
    }
    for profile in profiles() {
        if rewrite(&profile, &swap) {
            println!("updated    {} (shell hook)", profile.display());
        }
    }
    Ok(ac_core::exit::OK)
}

/// Finds the old home's path in text, with either separator (and JSON's doubled `\\`), and
/// swaps in the new one with the same separator.
struct Swap {
    re: Regex,
    to: Vec<String>,
}

impl Swap {
    fn new(from: &Path, to: &Path) -> Self {
        let parts = |p: &Path| -> Vec<String> {
            p.to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .split('/')
                .map(str::to_owned)
                .collect()
        };
        let from = parts(from);
        // The first separator is captured; the folder must end there (not Streams2).
        let mut re = String::from(if cfg!(windows) { "(?i)" } else { "" });
        for (i, part) in from.iter().enumerate() {
            if i == 1 {
                re.push_str(r"(/|\\\\|\\)");
            } else if i > 1 {
                re.push_str(r"(?:/|\\\\|\\)");
            }
            re.push_str(&regex::escape(part));
        }
        re.push_str(r"(?P<end>$|[^A-Za-z0-9_.\-])");
        Self {
            re: Regex::new(&re).expect("escaped"),
            to: parts(to),
        }
    }

    fn apply(&self, text: &str) -> String {
        self.re
            .replace_all(text, |c: &regex::Captures| {
                let sep = c.get(1).map_or("/", |m| m.as_str());
                format!("{}{}", self.to.join(sep), &c["end"])
            })
            .into_owned()
    }
}

fn rewrite_tree(dir: &Path, swap: &Swap, files: &mut usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if !matches!(entry.file_name().to_str(), Some("node_modules" | ".git")) {
                rewrite_tree(&path, swap, files);
            }
        } else if kind.is_file()
            && entry.metadata().is_ok_and(|m| m.len() <= MAX_TEXT)
            && rewrite(&path, swap)
        {
            *files += 1;
        }
    }
}

/// Rewrites one UTF-8 file in place if it names the old home; binary files are left alone.
fn rewrite(path: &Path, swap: &Swap) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let new = swap.apply(&text);
    if new == text {
        return false;
    }
    match fs::write(path, new) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("warning: could not update {}: {e}", path.display());
            false
        }
    }
}

/// Sets a user environment variable for new processes (Windows: `setx`).
fn set_user_env(name: &str, value: &str) -> bool {
    if !cfg!(windows) {
        println!("note       set {name}={value} in your shell profile");
        return false;
    }
    let ok = std::process::Command::new("setx")
        .args([name, value])
        .stdout(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("warning: could not set {name}; set it to {value} yourself");
    }
    ok
}

/// The PowerShell profiles, where `aftercast shell-hook pwsh` names the spool file.
fn profiles() -> Vec<PathBuf> {
    let docs = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "[Environment]::GetFolderPath('MyDocuments')",
        ])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|d| !d.is_empty());
    let Some(docs) = docs else {
        return Vec::new();
    };
    ["PowerShell", "WindowsPowerShell"]
        .iter()
        .filter_map(|d| fs::read_dir(Path::new(&docs).join(d)).ok())
        .flat_map(|e| e.flatten().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "ps1"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_every_spelling_of_the_old_home_and_only_it() {
        let s = Swap::new(Path::new(r"P:\Streams"), Path::new(r"P:\Aftercast"));
        assert_eq!(
            s.apply("P:/Streams/sessions/a.mp4"),
            "P:/Aftercast/sessions/a.mp4"
        );
        assert_eq!(s.apply(r"'P:\Streams\state\x'"), r"'P:\Aftercast\state\x'");
        assert_eq!(s.apply(r#""P:\\Streams\\a""#), r#""P:\\Aftercast\\a""#);
        assert_eq!(s.apply("P:/Streams"), "P:/Aftercast");
        assert_eq!(
            s.apply("P:/Streams2/a P:/Streams.bak"),
            "P:/Streams2/a P:/Streams.bak"
        );
        assert_eq!(s.apply("Q:/Streams/a"), "Q:/Streams/a");
    }

    #[test]
    fn moves_the_folder_and_rewrites_paths_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("Streams");
        fs::create_dir_all(old.join("sessions")).unwrap();
        let rec = format!(
            "path = \"{}\"\n",
            old.join("sessions/a.mp4")
                .to_string_lossy()
                .replace('\\', "/")
        );
        fs::write(old.join("sessions/session.toml"), &rec).unwrap();
        fs::write(old.join("blob.bin"), [0xff, 0xfe, 0x00]).unwrap();
        run(&Home::new(&old), Path::new("Aftercast")).unwrap();
        let new = tmp.path().join("Aftercast");
        assert!(!old.exists());
        let got = fs::read_to_string(new.join("sessions/session.toml")).unwrap();
        assert!(got.contains("/Aftercast/sessions/a.mp4"), "{got}");
        assert_eq!(fs::read(new.join("blob.bin")).unwrap(), [0xff, 0xfe, 0x00]);
    }
}
