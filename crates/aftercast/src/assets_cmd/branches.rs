//! The branches of the library, and a file moved between them.

use super::*;

/// A folder of the library as it is typed, or why it is none: `diaries/time`.
pub fn branch_name(typed: &str) -> Res<String> {
    let parts: Vec<&str> = typed.split(['/', '\\']).map(str::trim).collect();
    let bad = |p: &&str| {
        p.is_empty()
            || p.starts_with('.')
            || p.ends_with('.')
            || p.contains(|c: char| c.is_control() || "<>:\"|?*".contains(c))
    };
    if parts.iter().any(bad) {
        return Err(format!(
            "{typed:?} cannot be a folder's name: name it like diaries/time"
        ));
    }
    Ok(parts.join("/"))
}

/// Where `name` can go in `dir` without taking the place of another file.
pub(super) fn free_path(dir: &Path, name: &Path) -> PathBuf {
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name.extension().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.{ext}")),
            n => dir.join(format!("{stem} {n}.{ext}")),
        })
        .find(|p| !p.exists())
        .expect("one is free")
}

/// Puts an asset's file in another folder of the library; the projects that use it keep it.
pub fn move_to(home: &Home, cat: &Catalog, id: i64, branch: &str) -> Res<()> {
    let branch = branch_name(branch)?;
    let a = cat.get(id)?.ok_or_else(|| format!("no asset a{id}"))?;
    if a.branch == branch {
        return Ok(());
    }
    let dir = library_dir(home).join(&branch);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let to = free_path(&dir, &a.path);
    std::fs::rename(&a.path, &to).map_err(|e| format!("{}: {e}", a.path.display()))?;
    if let Err(e) = cat.moved(&a.path, &to, &branch) {
        let _ = std::fs::rename(&to, &a.path);
        return Err(e.to_string());
    }
    Ok(())
}

/// Copies files of this computer into a folder of the library; returns how many it took.
pub fn bring(home: &Home, cat: &Catalog, files: &[PathBuf], branch: &str) -> Res<usize> {
    let dir = library_dir(home).join(branch_name(branch)?);
    let good: Vec<&PathBuf> = files
        .iter()
        .filter(|f| f.is_file() && assets::kind_of(f).is_some())
        .collect();
    if good.is_empty() {
        return Err("Only pictures, videos, GIFs and sounds go in the library".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for f in &good {
        std::fs::copy(f, free_path(&dir, f)).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    scan(home, cat)
}

/// A project's branches of the library.
pub fn project_branches(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(PROJECT_BRANCHES))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| serde_json::from_value(v["branches"].clone()).ok())
        .unwrap_or_default()
}

pub fn set_project_branches(dir: &Path, branches: &[String]) -> Res<()> {
    let path = dir.join(PROJECT_BRANCHES);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut b = branches.to_vec();
    b.sort();
    b.dedup();
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&serde_json::json!({ "branches": b })).unwrap_or_default(),
    )
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// The API key a source needs, from the keyring.
pub fn key_for(source: Source) -> Res<Option<String>> {
    let Some(site) = source.key() else {
        return Ok(None);
    };
    crate::secret::resolve(&format!("keyring:{}", site.entry()))?
        .map(Some)
        .ok_or_else(|| {
            format!(
                "{} needs an API key: run `aftercast assets key {}`",
                source.name(),
                source.name()
            )
        })
}
