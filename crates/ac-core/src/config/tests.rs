#[test]
fn a_series_switches_its_own_post_steps() {
    use super::{Config, SeriesPost};
    let dir = tempfile::tempdir().unwrap();
    let home = crate::Home::new(dir.path());
    home.init().unwrap();
    let mut config = Config::default();
    let (path, none) = SeriesPost::of(&home, &config, "").unwrap();
    assert!(none.clean.is_none() && path.ends_with("idd/post.toml"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "clean = false\n").unwrap();
    let (_, own) = SeriesPost::of(&home, &config, "").unwrap();
    let voice = config.post.voice;
    own.apply(&mut config.post);
    assert_eq!((config.post.clean, config.post.voice), (false, voice));
    std::fs::write(&path, "claen = false\n").unwrap();
    assert!(SeriesPost::of(&home, &config, "").is_err());

    // Written by the editor: comments stay, a missing file and folder are made.
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    SeriesPost::save(&path, [("voice", Some(super::Value::Bool(false)))]).unwrap();
    let text = super::Value::Text("faster-whisper".into());
    SeriesPost::save(&path, [("transcriber", Some(text))]).unwrap();
    let (_, own) = SeriesPost::of(&home, &config, "").unwrap();
    own.apply(&mut config.post);
    assert_eq!(config.post.transcriber, super::Transcriber::FasterWhisper);
    assert_eq!(own.voice, Some(false));
    // The language and the model of a series, and what its edits start with.
    let hindi = super::Value::Text("hi".into());
    let pause = super::Value::Float(0.6);
    SeriesPost::save(
        &path,
        [("language", Some(hindi)), ("pause_max_s", Some(pause))],
    )
    .unwrap();
    SeriesPost::save(&path, [("frames", Some(super::Value::Bool(false)))]).unwrap();
    let (_, own) = SeriesPost::of(&home, &config, "").unwrap();
    own.apply(&mut config.post);
    assert_eq!(
        (config.post.language.as_str(), config.post.frames),
        ("hi", false)
    );
    assert_eq!(own.pause_max_s, Some(0.6));
    let bad = super::Value::Text("nothing".into());
    assert!(SeriesPost::save(&path, [("transcriber", Some(bad))]).is_err());
}

#[test]
fn set_value_keeps_comments_validates_and_resets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aftercast.toml");
    std::fs::write(
        &path,
        "# my config
[stream]
chapter_on_brb = true  # BRB chapters
",
    )
    .unwrap();
    set_value(&path, "stream.chapter_on_brb", Some(Value::Bool(false))).unwrap();
    set_value(&path, "tui.wrap_lines", Some(Value::Bool(true))).unwrap();
    set_value(
        &path,
        "bot.moderation.delete_links_from_non_mods",
        Some(Value::Bool(true)),
    )
    .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with(
            "# my config
"
        ),
        "{text}"
    );
    assert!(
        text.contains("chapter_on_brb = false # BRB chapters"),
        "{text}"
    );
    let config = Config::load(&path).unwrap();
    assert!(!config.stream.chapter_on_brb);
    assert!(config.tui.wrap_lines);
    assert!(config.bot.moderation.delete_links_from_non_mods);

    // A value of the wrong type is refused and the file is untouched.
    let err = set_value(
        &path,
        "stream.chapter_on_brb",
        Some(Value::Text("x".into())),
    );
    assert!(err.is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // None removes the key: the default applies again.
    set_value(&path, "stream.chapter_on_brb", None).unwrap();
    assert!(Config::load(&path).unwrap().stream.chapter_on_brb);
}

use super::*;
use crate::home::DEFAULT_CONFIG;

fn parse(text: &str) -> Result<Config> {
    parse_toml(Path::new("aftercast.toml"), text)
}

fn err(text: &str) -> String {
    parse(text).unwrap_err().to_string()
}

#[test]
fn overlay_frames_keep_their_own_defaults_and_validate() {
    let c = parse("[overlay.keys]\nx = -100\nalign = \"right\"\n").unwrap();
    assert_eq!((c.overlay.keys.x, c.overlay.keys.y), (-100, FRAMES[6].2));
    assert_eq!(c.overlay.keys.align, Align::Right);
    assert_eq!(c.overlay.keys.width, FRAMES[6].3);
    assert_eq!(c.overlay.captions, Framed::default());
    assert!(err("[overlay.keys]\nz = 1\n").contains("unknown field"));
    assert!(err("[overlay.keys]\nalign = \"middle\"\n").contains("unknown variant"));
    assert!(err("[overlay.now]\nbg = \"red\"\n").contains("#RRGGBB"));
    assert!(err("[overlay.now]\nopacity = 150\n").contains("percent"));
    assert_eq!(rgb("#0af"), Some((0, 170, 255)));
    assert_eq!(rgb("#FF5555"), Some((255, 85, 85)));
    assert_eq!(rgb("#FF555"), None);

    // Skins: a pack for all, an overlay's own on top; names that could not be files
    // are refused.
    let c = parse("[overlay]\nskin = \"clean\"\n[overlay.keys]\nskin = \"my-keys\"\n").unwrap();
    assert_eq!(
        (c.overlay.skin.as_str(), c.overlay.keys.skin.as_str()),
        ("clean", "my-keys")
    );
    assert_eq!(Config::default().overlay.skin, "nvim");
    assert!(err("[overlay]\nskin = \"../x\"\n").contains("skin"));
    assert!(err("[overlay.keys]\nskin = \"A B\"\n").contains("skin"));

    // Order: as set, then the rest as built in; unknown names are refused.
    let c = parse("[overlay]\norder = [\"keys\", \"now\", \"keys\"]\n").unwrap();
    let order = c.overlay.order();
    assert_eq!(&order[..3], ["keys", "now", "toast"]);
    assert_eq!(order.len(), 11);

    // The status bar's options: only dockable names in the order.
    let c =
        parse("[overlay.bar]\norder = [\"toast\", \"now\"]\nmarquee = true\nspeed = 90\n").unwrap();
    assert_eq!(c.overlay.bar.order, ["toast", "now"]);
    assert!(c.overlay.bar.marquee && c.overlay.bar.animate);
    assert!(err("[overlay.bar]\norder = [\"keys\"]\n").contains("can dock"));
    assert_eq!(Config::default().overlay.sound.volume, 70);
    assert_eq!(Config::default().overlay.sound.brb_clip, 30);

    // Behaviour: dock only the dockable, hide_when names another overlay.
    let c = parse(
        "[overlay.now]
dock = true
[overlay.keys]
hide_when = [\"question\"]
",
    )
    .unwrap();
    assert!(c.overlay.now.dock && !c.overlay.chapters.dock);
    assert_eq!(c.overlay.keys.hide_when, ["question"]);
    assert!(
        err("[overlay.keys]
dock = true
")
        .contains("cannot dock")
    );
    assert!(
        err("[overlay.keys]
hide_when = [\"keys\"]
")
        .contains("hide_when")
    );
    assert!(
        err("[overlay.keys]
hide_when = [\"No Such\"]
")
        .contains("hide_when")
    );
    // A name that could be a plugin id is accepted (the config cannot know which are installed).
    assert!(err("[overlay]\norder = [\"No Such\"]\n").contains("unknown overlay"));
    let c = parse("[overlay]\norder = [\"goal-bar\", \"keys\"]\n").unwrap();
    assert_eq!(&c.overlay.order()[..2], ["goal-bar", "keys"]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aftercast.toml");
    let list = Value::List(vec!["question".into(), "keys".into()]);
    set_value(&path, "overlay.order", Some(list)).unwrap();
    assert_eq!(
        Config::load(&path).unwrap().overlay.order()[..2],
        ["question", "keys"]
    );
}

#[test]
fn plugin_parts_are_saved_and_read_per_skin() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aftercast.toml");
    set_value(
        &path,
        "plugins.goal-bar.parts.nvim.qr.x",
        Some(Value::Int(120)),
    )
    .unwrap();
    set_value(
        &path,
        "plugins.goal-bar.parts.nvim.qr.y",
        Some(Value::Int(-4)),
    )
    .unwrap();
    let c = Config::load(&path).unwrap();
    let qr = &c.plugins["goal-bar"].parts["nvim"]["qr"];
    assert_eq!((qr.x, qr.y, qr.w), (Some(120), Some(-4), None));
    set_value(&path, "plugins.goal-bar.parts.nvim", None).unwrap();
    assert!(
        Config::load(&path).unwrap().plugins["goal-bar"]
            .parts
            .is_empty()
    );
    assert_eq!(raw_value(&path, "plugins.goal-bar.enabled"), None);
    set_value(&path, "plugins.goal-bar.enabled", Some(Value::Bool(false))).unwrap();
    assert_eq!(
        raw_value(&path, "plugins.goal-bar.enabled"),
        Some(toml::Value::Boolean(false))
    );
}

#[test]
fn default_file_parses() {
    let c = parse(DEFAULT_CONFIG).unwrap();
    assert_eq!(c.channel.episode_pad, 3);
    assert_eq!(c.obs.scenes.brb, "BRB");
    assert_eq!(c.bot.commands["links"].reply, Some(ReplyMode::Chat));
    assert_eq!(
        c.vars["support"]["kofi"].as_str(),
        Some("https://ko-fi.com/you")
    );
    assert_eq!(c.capture.secret_patterns.len(), 7);
    assert!(c.capture.secret_patterns[1].is_match(&format!("ghp_{}", "a".repeat(36))));
    assert_eq!(c.post.transcriber, Transcriber::Groq);
    assert_eq!(c.post.groq_text_model, "openai/gpt-oss-120b");
    assert_eq!(c.render.encoder, Encoder::H264Nvenc);
    assert_eq!(c.youtube.bot_profile, None);
}

#[test]
fn empty_file_yields_defaults_matching_default_file() {
    let empty = parse("").unwrap();
    let file = parse(DEFAULT_CONFIG).unwrap();
    // Spot-check a value from every section that has machine-independent defaults.
    assert_eq!(empty.channel.title_format, file.channel.title_format);
    assert_eq!(empty.paths.yt_dlp, file.paths.yt_dlp);
    assert_eq!(
        empty.youtube.daily_quota_reserve,
        file.youtube.daily_quota_reserve
    );
    assert_eq!(empty.obs.password, file.obs.password);
    assert_eq!(
        empty.stream.default_latency_s,
        file.stream.default_latency_s
    );
    assert_eq!(empty.readme.link_style, file.readme.link_style);
    assert_eq!(empty.bot.user_cooldown_s, file.bot.user_cooldown_s);
    assert_eq!(empty.overlay.accent, file.overlay.accent);
    assert_eq!(
        empty.capture.keys_trusted_apps,
        file.capture.keys_trusted_apps
    );
    assert_eq!(empty.capture.keys_deny_apps, file.capture.keys_deny_apps);
    assert_eq!(
        empty.capture.keys_deny_title_patterns.len(),
        file.capture.keys_deny_title_patterns.len()
    );
    assert_eq!(empty.hotkeys.checkpoint, file.hotkeys.checkpoint);
    assert_eq!(empty.post.silence_db, file.post.silence_db);
    assert_eq!(empty.render.keys_overlay, file.render.keys_overlay);
}

#[test]
fn unknown_key_reports_location() {
    let e = err("[channel]\nshort = \"IDD\"\nshrot = \"x\"\n");
    assert!(e.starts_with("aftercast.toml:3:1: "), "{e}");
    assert!(e.contains("shrot"), "{e}");
}

#[test]
fn invalid_values_report_location() {
    let e = err("[render]\nencoder = \"h265\"\n");
    assert!(e.starts_with("aftercast.toml:2:11: "), "{e}");

    let e = err("[capture]\nsecret_patterns = [\"ok\", \"(unclosed\"]\n");
    assert!(e.starts_with("aftercast.toml:2:"), "{e}");
    assert!(e.contains("invalid regex \"(unclosed\""), "{e}");

    let e = err("[overlay]\nport = 70000\n");
    assert!(e.starts_with("aftercast.toml:2:8: "), "{e}");
}

#[test]
fn syntax_error_reports_location() {
    let e = err("[channel\n");
    assert!(e.starts_with("aftercast.toml:1:"), "{e}");
    assert!(!e.contains('\n'), "{e}");
}

#[test]
fn missing_file_is_a_config_error() {
    let e = Config::load(Path::new("does/not/exist.toml")).unwrap_err();
    assert!(matches!(e, Error::ConfigMissing(_)));
    assert_eq!(e.exit_code(), crate::exit::CONFIG);
}

#[test]
fn secret_refs() {
    assert!(is_secret_ref("keyring:obs"));
    assert!(is_secret_ref("env:OBS_PASSWORD"));
    assert!(is_secret_ref(""));
    assert!(!is_secret_ref("hunter2"));
}

#[test]
fn brb_screen_is_arranged_per_skin() {
    let c = parse(
        "[overlay.brb_screen]
pfp_size = 300
pfp_x = 10

[overlay.brb_screen.skins.glass]
pfp_size = 500
qr_y = 7
",
    )
    .unwrap();
    let glass = c.overlay.brb_screen.effective("glass");
    assert_eq!(
        (
            glass["pfp_size"].as_i64(),
            glass["pfp_x"].as_i64(),
            glass["qr_y"].as_i64()
        ),
        (Some(500), Some(10), Some(7))
    );
    let plain = c.overlay.brb_screen.effective("clean");
    assert_eq!(
        (plain["pfp_size"].as_i64(), plain["qr_y"].as_i64()),
        (Some(300), None)
    );
}

#[test]
fn our_own_patterns_compile() {
    for p in patterns(DENY_TITLES).iter().chain(&patterns(SECRETS)) {
        assert!(!p.as_str().is_empty());
    }
}
