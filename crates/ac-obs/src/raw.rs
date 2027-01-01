//! What obws has no words for, said to OBS as it is.

use super::*;

/// A scene comes on as all the others again. OBS wants a `null` for that, which obws leaves out
/// of what it sends, so this one request goes over a connection of its own.
pub(super) async fn clear_transition(target: &Target, scene: &str) -> Result<(), String> {
    let ask = async {
        let url = format!("ws://{}:{}", target.host, target.port);
        let (mut ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| e.to_string())?;
        let hello = answer(&mut ws, 0).await?;
        let mut identify = serde_json::json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
        if let (Some(salt), Some(challenge)) = (
            hello["authentication"]["salt"].as_str(),
            hello["authentication"]["challenge"].as_str(),
        ) {
            let password = target.password.as_deref().unwrap_or_default();
            identify["authentication"] = proof(password, salt, challenge).into();
        }
        tell(&mut ws, 1, identify).await?;
        answer(&mut ws, 2).await?;
        let request = serde_json::json!({
            "requestType": "SetSceneSceneTransitionOverride", "requestId": "1",
            "requestData": { "sceneName": scene, "transitionName": null, "transitionDuration": null },
        });
        tell(&mut ws, 6, request).await?;
        let status = &answer(&mut ws, 7).await?["requestStatus"];
        match status["result"].as_bool() {
            Some(true) => Ok(()),
            _ => Err(status["comment"]
                .as_str()
                .unwrap_or("OBS refused")
                .to_owned()),
        }
    };
    tokio::time::timeout(Duration::from_secs(3), ask)
        .await
        .unwrap_or_else(|_| Err("OBS did not answer".into()))
}

pub(super) type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub(super) async fn tell(ws: &mut Socket, op: u8, d: serde_json::Value) -> Result<(), String> {
    use futures_util::SinkExt;
    let text = serde_json::json!({ "op": op, "d": d }).to_string();
    ws.send(text.into()).await.map_err(|e| e.to_string())
}

/// What the next message of kind `op` says.
pub(super) async fn answer(ws: &mut Socket, op: u8) -> Result<serde_json::Value, String> {
    use futures_util::StreamExt;
    while let Some(m) = ws.next().await {
        let m = m.map_err(|e| e.to_string())?;
        let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&m.into_data()) else {
            continue;
        };
        if v["op"] == op {
            return Ok(v["d"].take());
        }
    }
    Err("OBS closed the connection".into())
}

/// The password as obs-websocket wants to see it.
pub(super) fn proof(password: &str, salt: &str, challenge: &str) -> String {
    use base64::Engine;
    use sha2::Digest;
    let hash = |text: String| {
        base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(text.as_bytes()))
    };
    hash(hash(format!("{password}{salt}")) + challenge)
}
