//! The line to an overlay page: what it is sent, and when.

use super::*;

/// Who a page is: the host's own pages and other programs see everything; a plugin page (a
/// sandboxed document, whose requests say `Origin: null`) sees the streams its manifest lists.
pub(super) async fn ws(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    uri: axum::http::Uri,
    upgrade: WebSocketUpgrade,
) -> Response {
    let sandboxed = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|o| o == "null");
    let id = uri
        .query()
        .and_then(|q| q.split('&').find_map(|p| p.strip_prefix("plugin=")))
        .unwrap_or("")
        .to_owned();
    let page = id.clone();
    let view = sandboxed.then(|| {
        let reads = plugins::scan(&s.plugins)
            .into_iter()
            .find(|p| p.id == id)
            .map(|p| p.caps.reads)
            .unwrap_or_default();
        (id, reads)
    });
    upgrade.on_upgrade(move |socket| push(socket, s, view, page))
}

/// What a sandboxed plugin page may see of `msg`: its streams, the theme (with only its own
/// settings) and the reload signal for itself.
pub(super) fn visible_to(
    view: &Option<(String, Vec<String>)>,
    msg: &OverlayMsg,
) -> Option<OverlayMsg> {
    let Some((id, reads)) = view else {
        return Some(msg.clone());
    };
    match msg.overlay.as_str() {
        "theme" => {
            let mut m = msg.clone();
            if let Some(all) = m.data.get_mut("plugins").and_then(Value::as_object_mut) {
                all.retain(|k, _| k == id);
            }
            Some(m)
        }
        "__plugin" => (msg.data["id"] == *id).then(|| msg.clone()),
        "__suppress" => Some(msg.clone()),
        name => reads.iter().any(|r| r == name).then(|| msg.clone()),
    }
}

/// Whether OBS's page of overlay `id` plays its sample (`aftercast overlay edit`).
pub(super) fn sample_for(s: &Shared, id: &str) -> bool {
    s.edit.samples && !matches!(id, "brb" | "starting")
}

/// Sends the current overlay state, then every new message, until the page goes away.
/// First a hello saying whether this server's pages play samples: a page OBS keeps open
/// from another run reloads when it was the other kind.
pub(super) async fn push(
    mut socket: WebSocket,
    s: Arc<Shared>,
    view: Option<(String, Vec<String>)>,
    id: String,
) {
    let hello = OverlayMsg {
        overlay: "__hello".into(),
        action: Action::Update,
        data: serde_json::json!({ "sample": sample_for(&s, &id) }),
    };
    let hello = Message::Text(serde_json::to_string(&hello).expect("serializes").into());
    if socket.send(hello).await.is_err() {
        return;
    }
    let mut rx = s.overlays.tx.subscribe();
    let current: Vec<OverlayMsg> = s
        .overlays
        .last
        .lock()
        .expect("overlay state lock")
        .values()
        .filter_map(|m| visible_to(&view, m))
        .collect();
    let text = |m: &OverlayMsg| Message::Text(serde_json::to_string(m).expect("serializes").into());
    for msg in &current {
        if socket.send(text(msg)).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {
            msg = rx.recv() => match msg {
                Ok(msg) => if let Some(msg) = visible_to(&view, &msg)
                    && socket.send(text(&msg)).await.is_err() { return },
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(_)) => {} // pages only listen
                _ => return,
            },
        }
    }
}

pub(super) fn shared_overlays_for_tick(o: &Overlays) -> Overlays {
    o.clone()
}
