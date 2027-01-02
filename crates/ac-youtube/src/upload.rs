//! A large file to YouTube in pieces: after a break in the line it goes on where it was.

use std::path::Path;
use std::time::Duration;

use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::{Error, Result, api_error};

/// Google takes pieces of a multiple of 256 KB.
const PIECE: u64 = 8 << 20;
/// How often in a row a piece may fail.
const TRIES: u32 = 6;

fn lost(e: &std::io::Error) -> Error {
    Error::Broadcast(format!("the file could not be read: {e}"))
}

/// Sends `file` to `url` with what is said `about` it; what YouTube answers. `tell` hears how
/// far it is, and ends it with false.
pub(crate) async fn send(
    http: &reqwest::Client,
    token: &str,
    url: &str,
    about: &Value,
    file: &Path,
    tell: &mut impl FnMut(f64) -> bool,
) -> Result<Value> {
    let mut from = tokio::fs::File::open(file).await.map_err(|e| lost(&e))?;
    let total = from.metadata().await.map_err(|e| lost(&e))?.len();
    let begun = http
        .post(url)
        .bearer_auth(token)
        .header("x-upload-content-type", "video/*")
        .header("x-upload-content-length", total)
        .json(about)
        .send()
        .await?;
    let status = begun.status().as_u16();
    let to = begun.headers().get(LOCATION).and_then(|l| l.to_str().ok());
    let Some(to) = to.map(str::to_owned).filter(|_| status < 300) else {
        let body = begun.json().await.unwrap_or(Value::Null);
        return Err(api_error(status, &body));
    };
    let (mut at, mut failed) = (0, 0);
    loop {
        if !tell(at as f64 / total.max(1) as f64) {
            return Err(Error::Broadcast("stopped".into()));
        }
        // After a break YouTube says what it has; else the next piece.
        let request = http.put(&to).bearer_auth(token);
        let request = if failed > 0 {
            let asks = format!("bytes */{total}");
            request
                .header(CONTENT_RANGE, asks)
                .header(CONTENT_LENGTH, 0)
        } else {
            let end = (at + PIECE).min(total);
            let mut piece = vec![0; (end - at) as usize];
            let to = std::io::SeekFrom::Start(at);
            from.seek(to).await.map_err(|e| lost(&e))?;
            from.read_exact(&mut piece).await.map_err(|e| lost(&e))?;
            let range = format!("bytes {at}-{}/{total}", end.max(1) - 1);
            let request = request.header(CONTENT_TYPE, "video/*");
            request.header(CONTENT_RANGE, range).body(piece)
        };
        let why = match request.send().await {
            Ok(r) => match r.status().as_u16() {
                200..=299 => {
                    tell(1.0);
                    return Ok(r.json().await?);
                }
                308 => {
                    // `bytes=0-8388607`; nothing: it has nothing yet.
                    let has = r.headers().get(RANGE).and_then(|h| h.to_str().ok());
                    let last = has.and_then(|h| h.rsplit_once('-')?.1.parse::<u64>().ok());
                    (at, failed) = (last.map_or(0, |l| l + 1), 0);
                    continue;
                }
                status => {
                    let body = r.json().await.unwrap_or(Value::Null);
                    let why = api_error(status, &body);
                    if status < 500 {
                        return Err(why);
                    }
                    why
                }
            },
            Err(e) => e.into(),
        };
        failed += 1;
        if failed > TRIES {
            return Err(why);
        }
        tokio::time::sleep(Duration::from_millis(500 << failed)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::net::TcpListener;

    /// A server that takes the first piece, breaks off in the second, and then goes on.
    #[tokio::test]
    async fn it_goes_on_after_a_break() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let whole: Vec<u8> = (0..PIECE + 1000).map(|i| (i % 251) as u8).collect();
        let want = whole.clone();
        let place = at.clone();
        let server = tokio::spawn(async move {
            let (mut got, mut asked): (Vec<u8>, Vec<String>) = Default::default();
            for turn in 0..5 {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(s.read_u8().await.unwrap());
                }
                let head = String::from_utf8(head).unwrap().to_lowercase();
                let line = |k: &str| {
                    let l = head.lines().find_map(|l| l.strip_prefix(k));
                    l.unwrap_or_default().trim().to_owned()
                };
                let mut body = vec![0; line("content-length:").parse().unwrap_or(0)];
                s.read_exact(&mut body).await.unwrap();
                asked.push(line("content-range:"));
                let has = format!("308 Resume\r\nrange: bytes=0-{}", PIECE - 1);
                let answer = match turn {
                    0 => format!("200 OK\r\nlocation: {place}/go"),
                    1 => {
                        got.extend(body);
                        has
                    }
                    2 => "503 Busy".to_owned(),
                    3 => has,
                    _ => {
                        got.extend(body);
                        "200 OK\r\ncontent-type: application/json".to_owned()
                    }
                };
                let text = if turn == 4 { r#"{"id":"abc"}"# } else { "" };
                let n = text.len();
                let all = format!(
                    "HTTP/1.1 {answer}\r\ncontent-length: {n}\r\nconnection: close\r\n\r\n{text}"
                );
                tokio::io::AsyncWriteExt::write_all(&mut s, all.as_bytes())
                    .await
                    .unwrap();
            }
            (got, asked)
        });
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.mp4");
        std::fs::write(&file, &whole).unwrap();
        let mut told = Vec::new();
        let http = reqwest::Client::new();
        let mut tell = |f| {
            told.push(f);
            true
        };
        let done = send(&http, "t", &at, &json!({}), &file, &mut tell).await;
        assert_eq!(done.unwrap()["id"], "abc");
        let (got, asked) = server.await.unwrap();
        assert!(got == want);
        assert_eq!(asked[3], format!("bytes */{}", want.len()));
        assert_eq!(told.last(), Some(&1.0));
    }
}
