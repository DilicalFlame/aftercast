use super::*;

fn make(manifest: &str) -> (tempfile::TempDir, Result<Plugin, String>) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("overlay.toml"), manifest).unwrap();
    fs::write(
        dir.path().join("index.html"),
        "<html><head></head><body><div id=ac-frame></div></body></html>",
    )
    .unwrap();
    let p = Plugin::load(dir.path());
    (dir, p)
}

#[test]
fn manifest_loads_with_defaults_and_params() {
    let (_d, p) = make(
        "[overlay]\nid='goal'\nname='Goal'\napi=1\n[[param]]\nkey='goal'\ntype='number'\nmin=1\nmax=10\ndefault=5\n[[param]]\nkey='style'\ntype='select'\noptions=['bar','ring']\n",
    );
    let p = p.unwrap();
    assert_eq!(p.entry, "index.html");
    let mut cfg = PluginCfg::default();
    cfg.params.insert("goal".into(), toml::Value::Integer(7));
    cfg.params
        .insert("style".into(), toml::Value::String("nope".into()));
    let v = p.params_in_effect(Some(&cfg));
    assert_eq!(v["goal"], 7.0);
    assert_eq!(
        v["style"], "bar",
        "a value that is not an option falls back"
    );
    cfg.params.insert("goal".into(), toml::Value::Integer(99));
    assert_eq!(
        p.params_in_effect(Some(&cfg))["goal"],
        5,
        "out of range falls back"
    );
}

#[test]
fn manifest_errors_are_plain() {
    for bad in [
        "[overlay]\nid='Bad Id'\nname='x'\napi=1\n",
        "[overlay]\nid='ok'\nname='x'\napi=2\n",
        "[overlay]\nid='ok'\nname='x'\n",
        "[overlay]\nid='assets'\nname='x'\napi=1\n",
        "[overlay]\nid='ok'\nname='x'\napi=1\nentry='../x.html'\n",
        "[overlay]\nid='ok'\nname='x'\napi=1\n[[param]]\nkey='a'\ntype='dial'\n",
    ] {
        assert!(make(bad).1.is_err(), "{bad}");
    }
}

#[test]
fn a_plugin_docks_only_when_its_manifest_says_so() {
    let (_d, p) = make("[overlay]\nid='clk'\nname='Clock'\napi=1\n[dock]\nlabel='Time'\n");
    let p = p.unwrap();
    assert_eq!(p.dock.as_deref(), Some("Time"));
    let cfg = PluginCfg {
        dock: true,
        ..Default::default()
    };
    assert!(p.frame_in_effect(Some(&cfg)).dock);
    let (_d2, q) = make("[overlay]\nid='clk'\nname='Clock'\napi=1\n");
    assert!(
        !q.unwrap().frame_in_effect(Some(&cfg)).dock,
        "no [dock]: stays a frame"
    );
    // The label lands in the theme's CSS: nothing that could close the rule.
    assert!(
        make("[overlay]\nid='clk'\nname='C'\napi=1\n[dock]\nlabel='a}b'\n")
            .1
            .is_err()
    );
    let theme = crate::theme_with(
        &config::Overlay::default(),
        &[("clk".into(), p.frame_in_effect(Some(&cfg)))],
        &docks(&Config::default(), &[p]),
    );
    assert!(theme.contains("--dock-labels: clk=Time") && theme.contains("--docked: clk"));
}

#[test]
fn parts_and_migrations_are_read_and_checked() {
    let (_d, p) = make(
        "[overlay]\nid='goal'\nname='Goal'\napi=1\n[[param]]\nkey='n'\ntype='number'\ndefault=1\n[[part]]\nid='bar'\nlabel='The bar'\n[[migrate]]\nfrom='overlay.old.n'\nto='n'\n",
    );
    let p = p.unwrap();
    assert_eq!(p.parts, [("bar".to_owned(), "The bar".to_owned())]);
    assert!(p.accepts("n", &json!(3)) && !p.accepts("n", &json!("x")));
    assert_eq!(p.migrate.len(), 1);
    assert!(
        make("[overlay]\nid='goal'\nname='Goal'\napi=1\n[[migrate]]\nfrom='a'\nto='nope'\n")
            .1
            .is_err()
    );
    assert!(
        make("[overlay]\nid='goal'\nname='Goal'\napi=1\n[[part]]\nid='A b'\n")
            .1
            .is_err()
    );
    let policy = csp(&p, "127.0.0.1:7878");
    assert!(policy.contains("connect-src http://127.0.0.1:7878 ws://127.0.0.1:7878"));
    assert!(!csp(&p, "evil.com; script-src *").contains("script-src *"));
}

#[test]
fn shell_injects_the_host_tags() {
    let (_d, p) = make("[overlay]\nid='goal'\nname='Goal'\napi=1\n");
    let html = shell(&p.unwrap(), ":root{}", &json!({"id": "goal"})).unwrap();
    assert!(html.contains("<base href=\"/plugin/goal/\">"));
    assert!(html.contains("<body data-overlay=\"goal\">"));
    assert!(html.contains("/sdk/aftercast.js"));
}

#[test]
fn paths_stay_inside_the_folder() {
    assert!(safe_rel("a/b.js"));
    for bad in ["../x", "/etc/passwd", "a/../b", ".env", "a/.git/x", ""] {
        assert!(!safe_rel(bad), "{bad}");
    }
}
