//! The sound and the files of a project as the page plays them.

use super::*;

/// The speech as loudness, [`PEAKS_HZ`] bytes a second (0 to 255, square root of the peak
/// so quiet sounds show).
pub(super) async fn peaks(State(app): State<Arc<App>>) -> Response {
    let read = || -> std::result::Result<Vec<u8>, String> {
        let path = app.ctx()?.speech();
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(wav_peaks(&bytes, 16000 / PEAKS_HZ))
    };
    match read() {
        Ok(peaks) => ([(header::CONTENT_TYPE, "application/octet-stream")], peaks).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// The loudest sample of every `step` samples of a 16-bit mono WAV file.
pub(super) fn wav_peaks(wav: &[u8], step: usize) -> Vec<u8> {
    // Chunks after the 12-byte RIFF header: four letters, a length, the data.
    let mut at = 12;
    let mut pcm: &[u8] = &[];
    while at + 8 <= wav.len() {
        let len = u32::from_le_bytes([wav[at + 4], wav[at + 5], wav[at + 6], wav[at + 7]]) as usize;
        let body = at + 8;
        if &wav[at..at + 4] == b"data" {
            pcm = &wav[body..wav.len().min(body.saturating_add(len))];
            break;
        }
        at = body.saturating_add(len + len % 2);
    }
    pcm.chunks(step * 2)
        .map(|block| {
            let peak = block
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
                .max()
                .unwrap_or(0);
            ((f64::from(peak) / 32768.0).sqrt() * 255.0) as u8
        })
        .collect()
}

/// What the edit is cut from, for the page to play.
pub(super) async fn audio(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let heard = app.ctx().and_then(|ctx| {
        let source = edit::source(&ctx)?;
        // A recording with a picture is gigabytes: the page plays the speech taken from it.
        let video = ctx.master()?.width > 0 && source == ctx.master_video()?;
        Ok(if video { ctx.speech() } else { source })
    });
    match heard {
        Ok(path) => file(&path, &headers),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// The exported file.
pub(super) async fn out_file(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    match app.ctx() {
        Ok(ctx) => file(&edit::out_path(&ctx), &headers),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// A media file, whole or the byte range asked for (a player seeks with ranges).
pub(super) fn file(path: &Path, headers: &HeaderMap) -> Response {
    let Ok(mut f) = fs::File::open(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let total = f.metadata().map_or(0, |m| m.len());
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some("flac") => "audio/flac",
        Some("mp3") => "audio/mpeg",
        Some("m4a") => "audio/mp4",
        Some("mp4") => "video/mp4",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("wav") => "audio/wav",
        Some("ogg" | "opus") => "audio/ogg",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("apng") => "image/apng",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    let range = headers
        .get(header::RANGE)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| byte_range(h, total));
    let (from, to) = range.unwrap_or((0, total.saturating_sub(1)));
    // A player asks for "from here on" at every seek: answer a part, it asks for the next.
    let to = if range.is_some() {
        to.min(from + PART - 1)
    } else {
        to
    };
    let mut bytes = vec![0; (to + 1 - from).min(total) as usize];
    if f.seek(SeekFrom::Start(from)).is_err() || f.read_exact(&mut bytes).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, kind)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "no-store");
    if range.is_some() {
        response = response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {from}-{to}/{total}"));
    }
    response.body(Body::from(bytes)).expect("a response")
}

/// `bytes=a-b` or `bytes=a-` as the first and last byte of a file of `total` bytes.
pub(super) fn byte_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let last = total.checked_sub(1)?;
    let from: u64 = a.trim().parse().ok()?;
    let to = match b.trim() {
        "" => last,
        b => b.parse::<u64>().ok()?.min(last),
    };
    (from <= to).then_some((from, to))
}
