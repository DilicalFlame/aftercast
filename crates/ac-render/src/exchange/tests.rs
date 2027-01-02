use super::*;

/// A film of two pieces of a recording, one twice as fast, a picture that dissolves in, and two
/// sounds that cross.
fn film() -> Film {
    let file = |name: &str, still| File {
        name: name.into(),
        path: PathBuf::from(format!("C:/my films/{name}")),
        seconds: 60.0,
        size: (1920, 1080),
        rate: Some(Rate::of(30.0)),
        sound: true,
        still,
    };
    let part = |at, len, file, from, speed| Part {
        at,
        len,
        file,
        from,
        speed,
        name: "a & b".into(),
        gain: -6.0,
        fade: [0, 0],
        into: None,
        out: None,
        clip: Some(Clip::new("c1", "v1", 0.0, 1.0)),
        seg: None,
        edit: [0.0, 1.0],
        base: [0.0, 1.0],
        again: false,
    };
    let lane = |sound, track: Option<&str>, parts| Lane {
        name: "x".into(),
        sound,
        track: track.map(str::to_owned),
        parts,
    };
    let mut dissolved = part(60, 90, 1, 30, 1.0);
    dissolved.into = Some([10, 10]);
    let mut crossed = part(150, 50, 0, 300, 1.0);
    crossed.into = Some([15, 15]);
    Film {
        name: "By the sea".into(),
        rate: Rate::of(30.0),
        size: (1920, 1080),
        len: 300,
        files: vec![file("one.mp4", false), file("two.png", true)],
        lanes: vec![
            lane(
                false,
                None,
                vec![part(0, 120, 0, 30, 1.0), part(120, 180, 0, 300, 2.0)],
            ),
            lane(false, Some("v1"), vec![part(30, 30, 1, 0, 1.0), dissolved]),
            lane(true, Some("a2"), vec![part(50, 100, 0, 0, 1.0), crossed]),
        ],
        marks: vec![Mark {
            at: 130,
            len: 0,
            words: "here".into(),
            colour: String::new(),
        }],
        left: Sequence::default(),
        lost: Vec::new(),
    }
}

#[test]
fn an_edit_list_has_its_cuts_speeds_and_dissolves() {
    let f = film();
    let said = edl::list(&f, &f.lanes[0]);
    assert!(
        said.contains(
            "001  AX       V     C        00:00:01:00 00:00:05:00 00:00:00:00 00:00:04:00"
        ),
        "{said}"
    );
    assert!(
        said.contains(
            "002  AX       V     C        00:00:10:00 00:00:22:00 00:00:04:00 00:00:10:00"
        ),
        "{said}"
    );
    assert!(
        said.contains("M2   AX       060.0                00:00:10:00"),
        "{said}"
    );
    assert!(said.contains("* LOC: 00:00:04:10 YELLOW  here"), "{said}");
    let said = edl::list(&f, &f.lanes[1]);
    for want in [
        "001  AX       V     C        00:00:00:00 00:00:00:20 00:00:01:00 00:00:01:20",
        "002  AX       V     C        00:00:00:20 00:00:00:20 00:00:01:20 00:00:01:20",
    ] {
        assert!(said.contains(want), "{said}");
    }
    assert!(
        said.contains(
            "002  AX       V     D    020 00:00:00:20 00:00:04:00 00:00:01:20 00:00:05:00"
        ),
        "{said}"
    );
}

#[test]
fn final_cut_gets_one_story_with_the_rest_joined_to_it() {
    let said = fcpxml::xml(&film());
    for want in [
        "src=\"file:///C:/my%20films/one.mp4\"",
        // Twice as fast: its own clock is that of the clip as it plays.
        "offset=\"120/30s\" start=\"150/30s\" duration=\"180/30s\"",
        "<timept time=\"900/30s\" value=\"1800/30s\" interp=\"linear\"/>",
        // Joined to the first piece, which begins at its second 1.
        "<spine lane=\"1\" offset=\"60/30s\">",
        "<transition name=\"Cross Dissolve\" offset=\"20/30s\" duration=\"20/30s\"/>",
        // Each of the two sounds as long as it is heard, on lanes of their own.
        "lane=\"-1\" name=\"a &amp; b\" offset=\"80/30s\" start=\"0s\" duration=\"115/30s\"",
        "lane=\"-2\" name=\"a &amp; b\" offset=\"165/30s\" start=\"285/30s\" duration=\"65/30s\"",
        "<fadeIn type=\"easeIn\" duration=\"30/30s\"/>",
        "<marker start=\"160/30s\"",
    ] {
        assert!(said.contains(want), "{want}\n{said}");
    }
}

#[test]
fn a_place_is_told_from_the_middle_of_the_frame() {
    // The right half at its own shape: as high as half the frame, from the top.
    let (at, scale) = fcpxml::placed(Some([0.5, 0.0, 0.5, 0.0]), (1920, 1080), (1920, 1080));
    assert!((at[0] - 44.444).abs() < 0.01 && (at[1] - 25.0).abs() < 0.01 && scale == 0.5);
}

#[test]
fn a_link_and_a_path_are_the_same_file() {
    let dir = std::env::temp_dir().join(format!("ac-links-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a film 100%.mp4");
    fs::write(&file, "x").unwrap();
    let here = dir.join("t.otio");
    let link = otio::link(&file);
    assert!(link.starts_with("file:///") && link.ends_with("a%20film%20100%25.mp4"));
    assert_eq!(
        read::local(&link, &here).canonicalize().unwrap(),
        file.canonicalize().unwrap()
    );
    // Gone from where it was, it lies beside the timeline.
    assert!(read::local("/Volumes/old/a film 100%.mp4", &here).is_file());
    fs::remove_dir_all(&dir).unwrap();
}
