use super::*;

fn seg(start: f64, end: f64) -> Seg {
    Seg {
        start,
        end,
        speed: 1.0,
    }
}

#[test]
fn a_long_stretch_is_made_in_short_groups() {
    let chunks = chunked(&[seg(0.0, 1000.0)]);
    let starts = starts(&chunks);
    let groups = groups(&starts);
    assert_eq!(starts.last().unwrap().1.end, 1000.0);
    assert!(groups.len() > 30, "{}", groups.len());
}

#[test]
fn a_short_is_read_from_the_scenes_of_the_edit() {
    let made = Slices {
        width: 1920,
        height: 1080,
        fps: 30.0,
        of: String::new(),
        plan: vec![seg(0.0, 10.0), seg(20.0, 30.0)],
        sound: "s.m4a".into(),
        files: vec![Slice {
            from: 5.0,
            to: 20.0,
            path: "a.mp4".into(),
        }],
    };
    // Over what was cut out: both sides are read, each put where it was recorded.
    let r = made.cut(8.0, 22.0, 1.0).unwrap();
    assert!((r.at - 2.8).abs() < 1e-9 && (r.sound_at - 7.8).abs() < 1e-9);
    assert!((r.len - 4.4).abs() < 1e-9);
    let at = "if(lt(T,2.2000),-8.0000+(T-(-7.8000))*1.0000,12.0000+(T-(2.2000))*1.0000)";
    assert!(r.seen.contains(at), "{}", r.seen);
    assert!(r.seen.ends_with("trim=duration=14.0000"));
    assert!(made.cut(1.0, 3.0, 1.0).is_err());
}

#[test]
fn edit_time_skips_what_was_cut() {
    let plan = [seg(0.0, 10.0), seg(20.0, 30.0)];
    assert_eq!(edit_at(&plan, 5.0), 5.0);
    assert_eq!(edit_at(&plan, 15.0), 10.0);
    assert_eq!(edit_at(&plan, 25.0), 15.0);
    assert_eq!(edit_at(&plan, 99.0), 20.0);
}

#[test]
fn a_tilted_picture_is_read_back_from_a_wider_canvas() {
    assert_eq!(tilted([0.0, 0.0], (400, 200)), "");
    // Turned about the upright axis: the near side comes out taller than it was.
    let f = tilted([0.0, 30.0], (400, 200));
    let out: Vec<u32> = f
        .rsplit("crop=")
        .next()
        .unwrap()
        .split(':')
        .map(|n| n.parse().unwrap())
        .collect();
    assert!(out[0] < 440 && out[1] > 200, "{f}");
}

#[test]
fn shots_fill_the_edit_end_to_end() {
    let mut seq = Sequence::default();
    let mut a = Clip::new("a", "v1", 2.0, 6.0);
    a.into = Some("whip-left".into());
    let mut b = Clip::new("b", "v1", 6.0, 9.0);
    b.into = Some("push-up 0.3".into());
    seq.clips = vec![a, b, Clip::new("c", "v2", 0.0, 1.0)];
    let plan = [seg(0.0, 10.0)];
    let s = shots(&seq, "v1", &plan, 10.0);
    let spans: Vec<(f64, f64)> = s.iter().map(|s| (s.from, s.to)).collect();
    assert_eq!(spans, [(0.0, 2.0), (2.0, 6.0), (6.0, 9.0), (9.0, 10.0)]);
    let way = |i: usize| s[i].into.as_ref().map(|w| (w.x, w.len));
    assert_eq!(way(1), Some(("whipleft", 0.3)));
    assert_eq!(way(2), Some(("slideup", 0.3)));
    assert_eq!(s[3].into, None);
    assert_eq!(s[0].what, What::Gap);
    assert_eq!(s[1].what, What::Clip(0));
}

#[test]
fn a_clip_on_cut_out_time_shrinks_with_the_edit() {
    let seq = Sequence {
        clips: vec![Clip::new("a", "v1", 8.0, 25.0)],
        ..Sequence::default()
    };
    let plan = [seg(0.0, 10.0), seg(20.0, 30.0)];
    let s = shots(&seq, "v1", &plan, 20.0);
    let spans: Vec<(f64, f64)> = s.iter().map(|s| (s.from, s.to)).collect();
    assert_eq!(spans, [(0.0, 8.0), (8.0, 15.0), (15.0, 20.0)]);
}

#[test]
fn transitions_are_named_with_a_length() {
    assert_eq!(transition("cut"), None);
    let of = |w: &str| transition(w).map(|t| (t.x, t.len));
    assert_eq!(of("zoom"), Some(("zoomin", 0.5)));
    assert_eq!(of("flash 0.2"), Some(("fadewhite", 0.2)));
    assert_eq!(transition("nonsense"), None);
    for t in TRANSITIONS {
        assert!(transition(t).is_some() || matches!(*t, "cut" | "match"));
    }
}

#[test]
fn paths_are_quoted_for_filters() {
    assert_eq!(quoted(Path::new(r"P:\a\b c.mp3")), r"'P\:/a/b c.mp3'");
}

#[test]
fn a_moment_of_the_edit_is_found_in_the_recording() {
    // The second piece: from 2 s into the edit, 4 s into the recording.
    let (a, b) = (seg(0.0, 2.0), seg(5.0, 6.0));
    let r = recorded_at(&[(2.0, &b)], 2.0, 4.0);
    assert_eq!(r, "1.0000+(T-(0.0000))*1.0000");
    let r = recorded_at(&[(0.0, &a), (2.0, &b)], 0.0, 0.0);
    assert_eq!(
        r,
        "if(lt(T,2.0000),0.0000+(T-(0.0000))*1.0000,5.0000+(T-(2.0000))*1.0000)"
    );
}

#[test]
fn an_overlay_is_cropped_flipped_and_animated() {
    let mut c = Clip::new("a", "v2", 0.0, 4.0);
    c.crop = Some([0.5, 0.0, 0.9, 0.5]);
    c.flip_x = true;
    assert_eq!(
        cut_and_flip(&c),
        ",crop=iw*0.9000:ih*0.5000:iw*0.1000:ih*0.0000,hflip"
    );
    c.anim_in = Some("slide-up".into());
    c.anim_out = Some("pop".into());
    let (x, y, zoom) = animated(&c, (1.0, 5.0), (1000.0, 500.0));
    assert!(
        x.is_empty() && y.starts_with("+(90.0)*pow(1-clip((t-1.0000)/0.4500"),
        "{x} {y}"
    );
    assert!(zoom.unwrap().contains("(t-3.5500)"));
}

#[test]
fn overlapping_clips_take_lanes_and_lie_in_front() {
    let seq = Sequence {
        clips: vec![
            Clip::new("a", "v1", 0.0, 4.0),
            Clip::new("b", "v1", 2.0, 6.0),
            Clip::new("c", "v1", 4.0, 8.0),
        ],
        ..Sequence::default()
    };
    let plan = [seg(0.0, 8.0)];
    assert_eq!(lanes(&seq, "v1", &plan, 8.0), [(0, 0), (1, 1), (2, 0)]);
    // The scenes underneath are the lowest lane alone, end to end.
    let under: Vec<(f64, f64)> = shots(&seq, "v1", &plan, 8.0)
        .iter()
        .map(|s| (s.from, s.to))
        .collect();
    assert_eq!(under, [(0.0, 4.0), (4.0, 8.0)]);
}

#[test]
fn compose_mixes_ducked_music_under_the_voice() {
    let mut seq = Sequence::default();
    let mut m = Clip::new("m", "a3", 0.0, 10.0);
    m.duck = true;
    m.repeat = true;
    let mut o = Clip::new("o", "v2", 1.0, 3.0);
    o.place = Some([0.1, 0.1, 0.3, 0.0]);
    o.fade_in = 0.3;
    seq.clips = vec![m, o];
    let media = vec![
        Some((
            Media {
                path: "m.mp3".into(),
                from: 0.0,
                kind: MediaKind::Audio,
                read: Reading::default(),
            },
            Fit::Cover,
            Move::None,
        )),
        Some((
            Media {
                path: "o.png".into(),
                from: 0.0,
                kind: MediaKind::Image,
                read: Reading::default(),
            },
            Fit::Cover,
            Move::None,
        )),
    ];
    let look = Look::of(&Default::default(), &seq, true);
    assert_eq!((look.w, look.h), (640, 360));
    let plan = [seg(0.0, 10.0)];
    let mut g = String::new();
    let all = (0.0, 10.0);
    overlays(&mut g, "0:v", all, &seq, &plan, 10.0, &media, &look);
    let beside = Beside {
        spoken: vec![(2.0, 4.0)],
        room: Some(("room.wav".into(), vec![pt(1.0, 0.0), pt(2.0, 1.0)])),
        places: PathBuf::new(),
    };
    sound(&mut g, (&seq, &plan, 10.0), &media, "1:a", false, &beside);
    assert!(g.contains("amovie='m.mp3':loop=0"), "{g}");
    assert!(g.contains("volume='pow(10,(if(lt(t,1.4500)"), "{g}");
    assert!(g.contains("amovie='room.wav':loop=0"), "{g}");
    assert!(g.contains("[0:v][o0]overlay=x=64:y=36"), "{g}");
    assert!(g.contains("fade=t=in:st=0:d=0.300:alpha=1"), "{g}");
    assert!(g.ends_with("[aout]"), "{g}");
}

/// Everyone that was written before there were fields is made as it was, by ffmpeg's own.
#[test]
fn a_way_in_has_fields_after_its_name() {
    for name in TRANSITIONS
        .iter()
        .filter(|t| !matches!(**t, "cut" | "match"))
    {
        let w = transition(name).unwrap();
        assert!(!w.filter(w.len).contains("custom"), "{name}");
    }
    let w = transition("dip 0.6 colour=#fff ease=out at=middle sound=imports/a%20b.wav").unwrap();
    assert_eq!((w.len, w.ahead, w.colour), (0.6, 0.5, Some([255; 3])));
    assert_eq!(
        (w.ease, w.sound.as_deref()),
        (Ease::Out, Some("imports/a b.wav"))
    );
    assert_eq!(transition("dip what=1 0.3").unwrap().len, 0.3);
    assert_eq!(bt709([255; 3]).map(f64::round), [235.0, 128.0, 128.0]);
}

#[test]
fn a_way_in_may_begin_before_the_cut() {
    let mut seq = Sequence::default();
    let mut b = Clip::new("b", "v1", 4.0, 8.0);
    b.into = Some("dissolve 1 at=middle sound=a7".into());
    seq.clips = vec![Clip::new("a", "v1", 0.0, 4.0), b];
    let s = shots(&seq, "v1", &[seg(0.0, 8.0)], 8.0);
    assert_eq!(
        (s[0].to, s[1].from, s[1].lead, s[1].to),
        (3.5, 3.5, 0.5, 8.0)
    );
    // Its sound is heard as a clip of the effects, from where it begins.
    let heard = seq.sounded();
    let c = heard.clips.last().unwrap();
    assert_eq!((c.start, c.asset, c.track.as_str()), (3.5, Some(7), "a2"));
}

#[test]
fn the_recording_is_closer_at_every_other_cut() {
    let punch = Punch {
        sizes: [1.0, 1.12],
        about: [0.5, 0.4],
    };
    let sizes = |plan: &[Seg]| -> Vec<(f64, f64)> {
        let all = shots(&Sequence::default(), "v1", plan, edit::length(plan));
        let all = punched(all, &punch, plan, 30.0);
        all.iter().map(|s| (s.from, s.close[0])).collect()
    };
    let plan = [
        seg(0.0, 5.0),
        seg(6.0, 10.0),
        seg(10.0, 12.0),
        seg(14.0, 20.0),
    ];
    assert_eq!(sizes(&plan), [(0.0, 1.0), (5.0, 1.12), (11.0, 1.0)]);
    // One more cut, and those after it swap by themselves.
    let plan = [
        seg(0.0, 2.0),
        seg(3.0, 5.0),
        seg(6.0, 12.0),
        seg(14.0, 20.0),
    ];
    assert_eq!(
        sizes(&plan),
        [(0.0, 1.0), (2.0, 1.12), (4.0, 1.0), (10.0, 1.12)]
    );
}
