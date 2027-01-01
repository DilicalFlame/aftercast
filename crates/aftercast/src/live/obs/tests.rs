#[test]
fn launches_only_for_obs_on_this_computer() {
    for url in [
        "ws://127.0.0.1:4455",
        "ws://localhost:4455",
        "ws://[::1]:4455",
        "ws://localhost",
    ] {
        assert!(super::is_local(url), "{url}");
    }
    for url in [
        "ws://192.168.1.20:4455",
        "ws://localhost.example.com:4455",
        "ws://127.0.0.10:4455",
    ] {
        assert!(!super::is_local(url), "{url}");
    }
}
