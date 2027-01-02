use super::*;

fn home(name: &str) -> ac_core::Home {
    let dir = std::env::temp_dir().join(format!("ac-export-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    ac_core::Home::new(dir)
}

#[test]
fn every_preset_of_ours_reads_and_fits_its_file() {
    let home = home("ours");
    let all = presets(&home);
    assert_eq!(all.len(), OURS.len());
    for p in &all {
        assert!(!p.name.is_empty() && !p.what.is_empty(), "{}", p.id);
        // A kind of sound that the file cannot hold would only fail at the very end.
        let fits = match p.file.as_str() {
            "mp4" | "m4a" => p.sound == Sound::Aac,
            "mov" => matches!(p.sound, Sound::Aac | Sound::Pcm),
            "webm" => p.sound == Sound::Opus,
            "mp3" => p.sound == Sound::Mp3,
            "wav" => p.sound == Sound::Pcm,
            "flac" => p.sound == Sound::Flac,
            "gif" | "png" => p.sound == Sound::None,
            _ => true,
        };
        assert!(fits, "{}", p.id);
    }
}

#[test]
fn a_preset_of_the_owner_is_kept_used_and_taken_away() {
    let home = home("own");
    let small = presets(&home).remove(3);
    let mine = Preset {
        name: "For my class".into(),
        size: Some(480),
        ..small
    };
    let id = keep_preset(&home, &mine).unwrap();
    assert_eq!(id, "for-my-class");
    let ask = Ask {
        preset: id.clone(),
        ..Ask::default()
    };
    let plan = Plan::new(&home, ask, Vec::new()).unwrap();
    assert!(plan.preset.own);
    assert_eq!(plan.frame((1920, 1080)), (854, 480));
    assert_eq!(plan.frame((1080, 1920)), (480, 854));
    // It is not made larger than it is.
    assert_eq!(plan.frame((640, 360)), (640, 360));
    drop_preset(&home, &id).unwrap();
    assert!(drop_preset(&home, "youtube").is_err());
    assert!(
        keep_preset(
            &home,
            &Preset {
                name: "Short".into(),
                ..mine
            }
        )
        .is_err()
    );
}

#[test]
fn only_the_part_asked_for_and_a_folder_of_its_own() {
    let home = home("part");
    let range = |start: f64, end: f64, speed: f64| serde_json::json!({ "start": start, "end": end, "speed": speed });
    let item: Item = serde_json::from_value(serde_json::json!({
        "id": "full", "kind": "full", "slug": "a", "title": "A",
        "ranges": [range(10.0, 20.0, 1.0), range(30.0, 50.0, 2.0)],
    }))
    .unwrap();
    let cut = |r: &Range| Cut {
        start: r.start,
        end: r.end,
        speed: r.speed,
        suggested: [r.start, r.end],
        label: None,
    };
    let c = Checked {
        cuts: item.ranges.iter().map(cut).collect(),
        item,
        warnings: Vec::new(),
        errors: Vec::new(),
    };
    let of = |ask: Ask| Plan::new(&home, ask, Vec::new()).unwrap();
    let part = of(Ask {
        preset: "send".into(),
        from: Some(8.0),
        to: Some(13.0),
        ..Ask::default()
    });
    let got = part.within(&c).unwrap();
    let cuts: Vec<(f64, f64)> = got.cuts.iter().map(|c| (c.start, c.end)).collect();
    assert_eq!(cuts, [(18.0, 20.0), (30.0, 36.0)]);
    assert_eq!(got.item.ranges.len(), 2);
    let dir = Path::new("x");
    assert_eq!(part.folder(dir), dir.join("send 0m08.00-0m13.00"));
    assert_eq!(of(Ask::default()).folder(dir), dir);
    let late = of(Ask {
        from: Some(20.5),
        ..Ask::default()
    });
    assert!(late.within(&c).is_err());
}

#[test]
fn a_picture_says_who_made_it() {
    let home = home("xmp");
    let file = home.join("a.png");
    // A signature and an IHDR are all that is looked at.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([0; 17]);
    png.extend(b"rest");
    fs::write(&file, &png).unwrap();
    let about = About {
        title: "सागर & sea".into(),
        ..About::default()
    };
    about::into_png(&file, &about).unwrap();
    let got = fs::read(&file).unwrap();
    assert!(got.starts_with(&png[..33]) && got.ends_with(b"rest"));
    assert!(String::from_utf8_lossy(&got).contains("सागर &amp; sea"));
}

#[test]
fn what_is_made_together_lies_apart() {
    let home = ac_core::Home::new(std::env::temp_dir().join("ac-no-presets"));
    let folder = |preset: &str, dir: &str| {
        let ask = Ask {
            preset: preset.into(),
            ..Ask::default()
        };
        let plan = Plan::new(&home, ask, Vec::new()).unwrap();
        plan.folder(Path::new(dir))
            .to_string_lossy()
            .replace('\\', "/")
    };
    assert_eq!(folder("youtube", "out/fulls/a"), "out/fulls/a");
    assert_eq!(folder("short", "out/fulls/a"), "out/fulls/a/short");
    assert_eq!(folder("short", "out/shorts/a"), "out/shorts/a");
}
