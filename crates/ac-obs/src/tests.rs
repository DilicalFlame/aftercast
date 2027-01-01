use super::*;

#[test]
fn parses_urls() {
    let t = Target::parse("ws://127.0.0.1:4455", Some(String::new())).unwrap();
    assert_eq!(
        (t.host.as_str(), t.port, t.password),
        ("127.0.0.1", 4455, None)
    );
    let t = Target::parse("localhost", Some("pw".into())).unwrap();
    assert_eq!((t.host.as_str(), t.port), ("localhost", 4455));
    assert!(Target::parse("ws://h:x", None).is_err());
    assert!(Target::parse("wss://h:1", None).is_err());
}

#[test]
fn answers_the_challenge() {
    // The example in the obs-websocket protocol's own description.
    let salt = "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=";
    let challenge = "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=";
    assert_eq!(
        proof("supersecretpassword", salt, challenge),
        "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
    );
}

#[test]
fn blend_modes_there_and_back() {
    for name in [
        "normal", "additive", "subtract", "screen", "multiply", "lighten", "darken",
    ] {
        assert_eq!(blend_name(blend_mode(name).unwrap()), name);
    }
    assert!(blend_mode("else").is_none());
}

#[test]
fn translates_obs_events() {
    let json = r#"{"outputActive":true,"outputState":"OBS_WEBSOCKET_OUTPUT_STARTED","outputPath":"D:/a.mkv"}"#;
    let fields: serde_json::Value = serde_json::from_str(json).unwrap();
    let event: ObsEvent = serde_json::from_value(serde_json::json!({
        "eventType": "RecordStateChanged",
        "eventData": fields,
    }))
    .unwrap();
    assert_eq!(
        translate(event),
        Some(Update::Record {
            state: OutputState::Started,
            path: Some("D:/a.mkv".into())
        })
    );
    assert_eq!(output_state(ObsOutput::Stopping), None);
    assert_eq!(
        output_state(ObsOutput::Reconnected),
        Some(OutputState::Started)
    );
}
