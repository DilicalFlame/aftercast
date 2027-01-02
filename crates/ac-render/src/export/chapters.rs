//! Chapters in the file itself: their names for every player, and in an MP3 their pictures too,
//! which ffmpeg does not write.

use super::*;

/// Where a chapter begins, in seconds of the recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    pub at: f64,
    pub title: String,
}

/// A chapter of the file.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Mark {
    pub at: f64,
    /// The same moment in the recording, whose picture it has.
    pub rec: f64,
    pub title: String,
}

/// Those in the `cuts` of a video, by its own seconds. One that began before is the first.
pub(super) fn within(all: &[Chapter], cuts: &[Cut]) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    for c in all {
        let mut at = 0.0;
        // The first moment of the video from there on.
        let here = cuts.iter().find_map(|k| {
            let from = c.at.max(k.start);
            let here = (from < k.end).then(|| at + (from - k.start) / k.speed);
            at += k.out_len();
            here.map(|t| (t, from))
        });
        let Some((at, rec)) = here else { continue };
        let mark = Mark {
            at,
            rec,
            title: c.title.clone(),
        };
        match out.last_mut().filter(|l| mark.at - l.at < 0.5) {
            Some(last) => *last = mark,
            None => out.push(mark),
        }
    }
    if let Some(first) = out.first_mut() {
        first.at = 0.0;
    }
    out
}

fn ends(marks: &[Mark], total: f64) -> impl Iterator<Item = (&Mark, f64)> {
    let next = marks.iter().skip(1).map(|m| m.at);
    marks.iter().zip(next.chain([total]))
}

/// The same as ffmpeg reads them.
pub(super) fn listed(marks: &[Mark], total: f64) -> String {
    let mut out = ";FFMETADATA1\n".to_owned();
    for (m, end) in ends(marks, total) {
        let title = m.title.split_whitespace().collect::<Vec<_>>().join(" ");
        let title: String = (title.chars())
            .flat_map(|c| {
                let special = matches!(c, '=' | ';' | '#' | '\\');
                special.then_some('\\').into_iter().chain([c])
            })
            .collect();
        out += &format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={:.0}\nEND={:.0}\ntitle={title}\n",
            m.at * 1000.0,
            end * 1000.0
        );
    }
    out
}

/// The picture of each, where the recording or the made video has one: small JPEGs in `dir`.
pub(super) fn pictures(ctx: &mut Ctx, dir: &Path, marks: &[Mark]) -> Vec<Option<PathBuf>> {
    let shown = ctx.shown().is_ok_and(|m| m.width > 0);
    let Some(video) = ctx.shown_video().ok().filter(|v| shown && v.is_file()) else {
        return Vec::new();
    };
    let one = |(i, m): (usize, &Mark)| {
        let to = dir.join(format!("chapter-{i}.jpg"));
        // A little after it begins: the first frame may still be the last picture.
        let args: [OsString; 10] = [
            "-ss".into(),
            format!("{:.3}", m.rec + 0.5).into(),
            "-i".into(),
            video.clone().into(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            "scale=-2:600".into(),
            "-q:v".into(),
            "4".into(),
        ];
        let args = args.into_iter().chain([to.clone().into()]);
        tool::ffmpeg(ctx, args, 0.0).ok().filter(|_| to.exists())?;
        Some(to)
    };
    marks.iter().enumerate().map(one).collect()
}

/// A frame of an ID3 tag.
fn frame(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend([0, 0]);
    out.extend(body);
    out
}

/// Seven bits to a byte, as the size of a tag is written.
fn synced(n: usize) -> [u8; 4] {
    [21, 14, 7, 0].map(|s| ((n >> s) & 0x7f) as u8)
}

/// Writes the chapters with their `pictures` into the tag ffmpeg gave the MP3.
pub(super) fn into_mp3(
    file: &Path,
    marks: &[Mark],
    pictures: &[Option<PathBuf>],
    total: f64,
) -> Result<()> {
    let data = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let data = with_pictures(&data, marks, pictures, total)
        .ok_or("the MP3 has no tag to put the chapters into")?;
    ac_core::write_atomic(file, data).map_err(|e| e.to_string())
}

fn with_pictures(
    data: &[u8],
    marks: &[Mark],
    pictures: &[Option<PathBuf>],
    total: f64,
) -> Option<Vec<u8>> {
    let head = data.get(..10).filter(|h| h.starts_with(b"ID3\x03"))?;
    let size = head[6..].iter().fold(0, |n, b| n << 7 | usize::from(*b));
    let (mut tag, sound) = (data.get(10..10 + size)?, data.get(10 + size..)?);
    let mut frames = Vec::new();
    while let Some(head) = tag.get(..10).filter(|h| h[0] != 0) {
        let len = u32::from_be_bytes(head[4..8].try_into().ok()?) as usize;
        let whole = tag.get(..10 + len)?;
        if !matches!(&head[..4], b"CHAP" | b"CTOC") {
            frames.extend(whole);
        }
        tag = &tag[10 + len..];
    }
    let marks = &marks[..marks.len().min(255)];
    let mut list = b"toc\0\x03".to_vec();
    list.push(marks.len() as u8);
    for i in 0..marks.len() {
        list.extend(format!("ch{i}\0").bytes());
    }
    frames.extend(frame(b"CTOC", &list));
    for (i, (m, end)) in ends(marks, total).enumerate() {
        let mut body = format!("ch{i}\0").into_bytes();
        for t in [m.at, end] {
            body.extend(((t * 1000.0).round() as u32).to_be_bytes());
        }
        body.extend([0xff; 8]);
        let mut title = vec![1, 0xff, 0xfe];
        title.extend(m.title.encode_utf16().flat_map(u16::to_le_bytes));
        body.extend(frame(b"TIT2", &title));
        let picture = pictures.get(i).cloned().flatten();
        if let Some(jpg) = picture.and_then(|p| fs::read(p).ok()) {
            let mut all = b"\0image/jpeg\0\0\0".to_vec();
            all.extend(jpg);
            body.extend(frame(b"APIC", &all));
        }
        frames.extend(frame(b"CHAP", &body));
    }
    let mut out = b"ID3\x03\0\0".to_vec();
    out.extend(synced(frames.len()));
    out.extend(frames);
    out.extend(sound);
    Some(out)
}

#[test]
fn chapters_follow_the_cuts_and_an_mp3_keeps_its_sound() {
    let cut = |start: f64, end: f64, speed: f64| Cut {
        start,
        end,
        speed,
        suggested: [start, end],
        label: None,
    };
    let all: Vec<Chapter> = [(0.0, "Start"), (12.0, "Cut out"), (20.0, "Later; #2")]
        .map(|(at, t)| Chapter {
            at,
            title: t.into(),
        })
        .into();
    // 5 to 10 and 20 to 40 at twice its speed: what began at 12 begins with what follows.
    let marks = within(&all, &[cut(5.0, 10.0, 1.0), cut(20.0, 40.0, 2.0)]);
    let at: Vec<(f64, &str)> = marks.iter().map(|m| (m.at, &*m.title)).collect();
    assert_eq!(at, [(0.0, "Start"), (5.0, "Later; #2")]);
    let text = listed(&marks, 15.0);
    assert!(text.contains("START=5000\nEND=15000\ntitle=Later\\; \\#2"));

    let mut mp3 = b"ID3\x03\0\0".to_vec();
    let old = [frame(b"TIT2", b"\0Talk"), frame(b"CHAP", b"old\0")].concat();
    mp3.extend(synced(old.len() + 3));
    mp3.extend(&old);
    mp3.extend([0, 0, 0]);
    mp3.extend(b"\xff\xfbsound");
    let new = with_pictures(&mp3, &marks, &[], 15.0).unwrap();
    assert!(new.ends_with(b"\xff\xfbsound"));
    let has = |what: &[u8]| new.windows(what.len()).filter(|w| *w == what).count();
    assert_eq!(
        (has(b"CHAP"), has(b"CTOC"), has(b"old"), has(b"Talk")),
        (2, 1, 0, 1)
    );
}
