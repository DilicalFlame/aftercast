//! What the library can do without: twice there, broken, left over.

use super::*;

/// What `clean` found: one thing twice (kept, the others), and things too small to use.
pub struct Found {
    pub twice: Vec<(Asset, Vec<Asset>)>,
    pub small: Vec<Asset>,
}

/// Finds the same footage, picture or sound twice, by what is in it (frames for pictures
/// and videos, a sound's shape for sounds), and videos and pictures under `min` pixels on
/// their short side. Of each set the copy with its credit, then the largest picture, then
/// the longest, is kept.
pub fn find_clean(home: &Home, cat: &Catalog, min: i64, stop: &AtomicBool) -> Res<Found> {
    let every = cat.files()?;
    let all: Vec<&Asset> = every.iter().filter(|a| a.parent.is_none()).collect();
    // A split video is seen by the thumbnails of its parts; any other by its own.
    let mut parts: std::collections::HashMap<i64, Vec<&Asset>> = std::collections::HashMap::new();
    for a in every.iter().filter(|a| a.parent.is_some()) {
        parts.entry(a.parent.unwrap_or(0)).or_default().push(a);
    }
    let pictures: Vec<Value> = all
        .iter()
        .filter(|a| a.kind != "audio")
        .filter_map(|a| {
            let (w, h) = (a.width?, a.height?);
            let frames: Vec<Value> = parts
                .get(&a.id)
                .map(|p| p.to_vec())
                .unwrap_or_else(|| vec![*a])
                .into_iter()
                .filter(|p| thumb(home, p.id).exists())
                .map(|p| serde_json::json!({ "image": thumb(home, p.id), "tiles": tiles(p) }))
                .collect();
            (h > 0 && !frames.is_empty()).then(|| {
                serde_json::json!({ "id": a.id, "aspect": w as f64 / h as f64,
                    "video": a.kind == "video", "frames": frames })
            })
        })
        .collect();
    let sounds: Vec<Value> = all
        .iter()
        .filter(|a| a.kind == "audio")
        .map(|a| serde_json::json!({ "id": a.id, "path": a.path }))
        .collect();
    let job = serde_json::json!({ "pictures": pictures, "sounds": sounds });
    // Sets of one thing, joined pair by pair; a copy is only dropped for the one kept when the
    // two matched each other (a chain through a third proves nothing).
    let mut pairs: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    let mut set: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    fn top(set: &mut std::collections::HashMap<i64, i64>, id: i64) -> i64 {
        let up = *set.get(&id).unwrap_or(&id);
        if up == id {
            return id;
        }
        let t = top(set, up);
        set.insert(id, t);
        t
    }
    helper(home, "dupes", &job, stop, |v| {
        if let Some([a, b]) = v["pair"]
            .as_array()
            .and_then(|p| <[Value; 2]>::try_from(p.clone()).ok())
        {
            let (a, b) = (a.as_i64().unwrap_or(0), b.as_i64().unwrap_or(0));
            pairs.insert((a.min(b), a.max(b)));
            let (a, b) = (top(&mut set, a), top(&mut set, b));
            if a != b {
                set.insert(b, a);
            }
        }
    })?;
    let mut groups: std::collections::BTreeMap<i64, Vec<Asset>> = std::collections::BTreeMap::new();
    let ids: Vec<i64> = set.keys().copied().collect();
    for id in ids {
        let t = top(&mut set, id);
        if let Some(a) = all.iter().find(|a| a.id == id) {
            groups.entry(t).or_default().push((*a).clone());
        }
    }
    let mut twice = Vec::new();
    for (t, mut v) in groups {
        if let Some(a) = all.iter().find(|a| a.id == t)
            && !v.iter().any(|x| x.id == t)
        {
            v.push((*a).clone());
        }
        // The copy that carries its credit first (a file found on disk has none), then the
        // largest picture, then the longest.
        let best = |a: &Asset| {
            (
                a.author.is_some() || a.license.is_some(),
                a.width.unwrap_or(0) * a.height.unwrap_or(0),
                (a.duration.unwrap_or(0.0) * 10.0) as i64,
                -a.id,
            )
        };
        v.sort_by_key(|a| std::cmp::Reverse(best(a)));
        let keep = v.remove(0);
        v.retain(|a| pairs.contains(&(keep.id.min(a.id), keep.id.max(a.id))));
        if !v.is_empty() {
            twice.push((keep, v));
        }
    }
    let dropped: std::collections::HashSet<i64> = twice
        .iter()
        .flat_map(|(_, v)| v.iter().map(|a| a.id))
        .collect();
    let small = all
        .iter()
        .filter(|a| a.kind != "audio" && !dropped.contains(&a.id))
        .filter(|a| matches!((a.width, a.height), (Some(w), Some(h)) if w.min(h) < min))
        .map(|a| (*a).clone())
        .collect();
    Ok(Found { twice, small })
}

/// Moves a whole file into `.trash` under its library root (keeping its folders), and out of
/// the catalog. Nothing is deleted: emptying .trash is the owner's.
pub fn trash(home: &Home, cat: &mut Catalog, id: i64) -> Res<(Vec<i64>, PathBuf)> {
    let roots = cat.roots()?;
    let Some(a) = cat.get(id)? else {
        return Err(format!("no asset a{id}"));
    };
    let Some(root) = roots.iter().find(|r| a.path.starts_with(r)) else {
        return Err(format!(
            "{} is outside the library's folders",
            a.path.display()
        ));
    };
    let to = root
        .join(".trash")
        .join(a.path.strip_prefix(root).unwrap_or(&a.path));
    std::fs::create_dir_all(to.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    // Out of the catalog first: should the move then fail, the file is only found again.
    let ids = cat.remove(id)?.0;
    for gone in &ids {
        let _ = std::fs::remove_file(thumb(home, *gone));
    }
    std::fs::rename(&a.path, &to).map_err(|e| format!("{}: {e}", a.path.display()))?;
    Ok((ids, to))
}

pub(super) fn clean(
    home: &Home,
    cat: &mut Catalog,
    min: i64,
    delete: bool,
    kind: Option<&str>,
) -> Res<()> {
    let stop = AtomicBool::new(false);
    let found = match kind {
        // A whole kind: no looking for twins or sizes.
        Some(k) => Found {
            twice: Vec::new(),
            small: cat
                .list()?
                .into_iter()
                .filter(|a| a.parent.is_none() && a.kind == k)
                .collect(),
        },
        None => find_clean(home, cat, min, &stop)?,
    };
    let size = |a: &Asset| match (a.width, a.height) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        _ => a.duration.map(|d| format!("{d:.1} s")).unwrap_or_default(),
    };
    let mut out: Vec<&Asset> = Vec::new();
    for (keep, others) in &found.twice {
        println!(
            "same thing: keep a{} {} ({})",
            keep.id,
            keep.path.display(),
            size(keep)
        );
        for o in others {
            println!(
                "            drop a{} {} ({})",
                o.id,
                o.path.display(),
                size(o)
            );
            out.push(o);
        }
    }
    for a in &found.small {
        let why = if kind.is_some() {
            "every one: "
        } else {
            "too small:  "
        };
        println!("{why}a{} {} ({})", a.id, a.path.display(), size(a));
        out.push(a);
    }
    let n = out.len();
    if !delete {
        println!("{n} to remove; --delete moves them to the library's .trash");
        return Ok(());
    }
    let ids: Vec<i64> = out.iter().map(|a| a.id).collect();
    let mut moved = 0;
    for id in ids {
        match trash(home, cat, id) {
            Ok(_) => moved += 1,
            Err(e) => eprintln!("a{id}: {e}"),
        }
    }
    println!("{moved} of {n} moved to .trash in the library's folders; delete .trash when sure");
    Ok(())
}

/// Deletes an asset: a scene leaves the catalog (its film stays for its other scenes); a
/// whole file goes to `.trash` under its library root, so a slip is undone by moving it back.
pub fn delete(home: &Home, cat: &mut Catalog, id: i64) -> Res<Vec<i64>> {
    let Some(a) = cat.get(id)? else {
        return Err(format!("no asset a{id}"));
    };
    if a.parent.is_none() {
        return Ok(trash(home, cat, id)?.0);
    }
    let ids = cat.remove(id)?.0;
    for id in &ids {
        let _ = std::fs::remove_file(thumb(home, *id));
    }
    Ok(ids)
}
