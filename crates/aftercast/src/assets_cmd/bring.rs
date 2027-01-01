//! Files brought in: from a folder, or found online and fetched.

use super::*;

/// Downloads one item into `folder` and puts it in the catalog.
pub(super) fn take(
    client: &reqwest::blocking::Client,
    cat: &Catalog,
    dir: &Path,
    source: Source,
    folder: &str,
    item: Item,
) -> Res<()> {
    let url = fetch::resolve(client, source, &item)?
        .ok_or_else(|| format!("{}: nothing small enough to download", item.id))?;
    let id = file_id(&item.id);
    let to = dir.join(folder).join(format!(
        "{}-{id}.{}",
        source.name(),
        fetch::extension(&url, &item.kind)
    ));
    let max = if item.kind == "video" {
        fetch::MAX_VIDEO
    } else {
        fetch::MAX_OTHER
    };
    let bytes = fetch::download(client, &url, &to, max)?;
    cat.add(&NewAsset {
        path: to,
        branch: folder.to_owned(),
        kind: assets::kind_of(Path::new(&url))
            .filter(|k| *k == "gif")
            .unwrap_or(&item.kind)
            .into(),
        source: Some(source.name().into()),
        source_id: Some(item.id),
        page: item.page,
        author: item.author,
        license: Some(item.license),
        credit: item.credit,
        title: item.title,
        tags: Some(item.tags.join(", ")).filter(|t| !t.is_empty()),
        bytes,
    })?;
    Ok(())
}

/// Downloads up to `count` new items a query into its folder; returns how many came.
pub fn fetch_queries(
    home: &Home,
    cat: &Catalog,
    source: Source,
    plan: &[(String, String)],
    count: usize,
    budget: u64,
    r: &Report,
) -> Res<usize> {
    let dir = library_dir(home);
    let key = key_for(source)?;
    let client = fetch::client();
    let (mut all, mut of) = (0, plan.len() * count);
    let thrown = trashed(&dir, source);
    'queries: for (folder, query) in plan {
        // `count` is how many the folder holds from this source: a run again tops it up.
        let have = already(&dir.join(folder), source).min(count);
        let (mut got, mut page) = (have, 1);
        of -= have; // those are no work of this run
        while got < count {
            if r.stopped() {
                break 'queries;
            }
            let items = match fetch::search(&client, source, query, page, key.as_deref()) {
                Ok(items) => items,
                Err(e) => {
                    (r.say)(&format!("{query}: {e}"));
                    break;
                }
            };
            if items.is_empty() {
                break;
            }
            for item in items {
                if got >= count || r.stopped() {
                    break;
                }
                if cat.has_source(source.name(), &item.id) || thrown.contains(&file_id(&item.id)) {
                    continue;
                }
                if cat.bytes_under(&dir) >= budget {
                    (r.say)("the library reached its budget");
                    break 'queries;
                }
                match take(&client, cat, &dir, source, folder, item) {
                    Ok(()) => {
                        got += 1;
                        all += 1;
                        (r.step)(source.name(), all, of);
                    }
                    Err(e) => (r.say)(&e),
                }
            }
            page += 1;
        }
        // A query that ran dry gives its unused share back to the total.
        of -= count - got;
        (r.step)(source.name(), all, of);
    }
    Ok(all)
}

/// How many files a folder holds from a source, of the kind it gives.
/// An item's id as it stands in its file's name.
pub(super) fn file_id(id: &str) -> String {
    id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_")
}

/// The ids from `source` whose files were moved to the library's .trash: a fetch does not
/// bring back what clean threw out (a file in .trash is out of the catalog).
pub(super) fn trashed(dir: &Path, source: Source) -> std::collections::HashSet<String> {
    let prefix = format!("{}-", source.name());
    let mut out = std::collections::HashSet::new();
    let mut todo = vec![dir.join(".trash")];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Some(id) = p
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix(&prefix))
            {
                out.insert(id.to_owned());
            }
        }
    }
    out
}

pub(super) fn already(folder: &Path, source: Source) -> usize {
    let kind = match source {
        Source::OpenverseImages | Source::NasaImages | Source::PixabayImages => "image",
        Source::OpenverseAudio | Source::Freesound => "audio",
        Source::WikimediaGifs => "gif",
        Source::NasaVideos | Source::ArchiveFilms | Source::WikimediaVideos => "video",
    };
    let prefix = format!("{}-", source.name());
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .filter(|e| assets::kind_of(&e.path()) == Some(kind))
        .count()
}

/// Downloads items chosen by hand, each into its folder; returns how many came.
pub fn fetch_items(
    home: &Home,
    cat: &Catalog,
    source: Source,
    items: Vec<(String, Item)>,
    r: &Report,
) -> Res<usize> {
    let dir = library_dir(home);
    let client = fetch::client();
    let of = items.len();
    let mut got = 0;
    let thrown = trashed(&dir, source);
    for (n, (folder, item)) in items.into_iter().enumerate() {
        if r.stopped() {
            break;
        }
        (r.step)("downloading", n, of);
        if cat.has_source(source.name(), &item.id) || thrown.contains(&file_id(&item.id)) {
            continue;
        }
        match take(&client, cat, &dir, source, &folder, item) {
            Ok(()) => got += 1,
            Err(e) => (r.say)(&e),
        }
    }
    (r.step)("downloading", of, of);
    Ok(got)
}
