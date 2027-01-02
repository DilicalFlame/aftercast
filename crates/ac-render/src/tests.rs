use super::*;

fn word(w: &str, start: f64, end: f64) -> Word {
    Word {
        w: w.into(),
        start,
        end,
        p: Some(0.9),
        ..Word::default()
    }
}

#[test]
fn an_upright_frame_is_a_window_or_layers() {
    let at = |x| {
        Vertical {
            x,
            ..Vertical::default()
        }
        .graph(&[], "a", "b", "t", (1920, 1080), 5.0, 30.0)
    };
    assert_eq!(
        at(0.0),
        "[a]crop=ih*1080/1920:ih:(iw-ih*1080/1920)*0.0000:0,scale=1080:1920,setsar=1[b]"
    );
    assert!(at(7.0).contains("*1.0000:0"));
    let fit = Vertical {
        fit: true,
        ..Vertical::default()
    }
    .graph(&[], "a", "b", "t", (1920, 1080), 5.0, 30.0);
    assert!(fit.contains("gblur") && fit.ends_with("setsar=1[b]"));
    let item: Item = serde_json::from_value(serde_json::json!({
            "id": "1", "kind": "short", "title": "t", "slug": "t",
            "ranges": [{"start": 0, "end": 1}],
            "vertical": {"layers": [
                {"name": "screen", "from": {"x": 0, "y": 0, "w": 0.7, "h": 1}, "to": {"x": 0, "y": 0, "w": 1, "h": 0.65}},
                {"name": "camera", "from": {"x": 0.75, "y": 0.6, "w": 0.25, "h": 0.4}, "to": {"x": 0, "y": 0.65, "w": 1, "h": 0.35}}
            ]}
        }))
        .unwrap();
    let v = item.vertical.clone().unwrap();
    assert_eq!((v.x, v.layers.len()), (0.5, 2));
    let g = v.graph(&[], "a", "b", "t", (1920, 1080), 5.0, 30.0);
    assert!(g.starts_with("[a]split=3[tb][tl0][tl1];"));
    assert!(g.contains("scale=1080:1248:force_original_aspect_ratio=increase,crop=1080:1248"));
    assert!(g.ends_with("[tc1][tp1]overlay=0:1248[b]"));
    // A stretch's own layers take the place of the video's.
    let mut moving = v.layers[..1].to_vec();
    moving[0].end = Some(Rect {
        x: 0.2,
        y: 0.2,
        w: 0.35,
        h: 0.5,
    });
    // Layers kept but not used; a framing kept but not used.
    let mut plain = v.clone();
    plain.plain = true;
    assert!(
        plain
            .graph(&v.layers, "a", "b", "t", (1920, 1080), 5.0, 30.0)
            .starts_with("[a]crop=")
    );
    plain.off = true;
    let wide = Item {
        vertical: Some(plain),
        ..item.clone()
    };
    assert!(wide.upright().is_none() && item.upright().is_some());
    // What is only in the camera layer is painted over in the screen's picture.
    let mut once = v.layers.clone();
    once[1].only = true;
    let g = v.graph(&once, "a", "b", "t", (1920, 1080), 5.0, 30.0);
    assert!(g.contains("[tl0]split[t0x1a][t0x1s];[t0x1s]crop=6:432:1433:648,scale=480:432"));
    assert!(g.contains("[t0x1h]crop=") && g.contains("[tl1]crop="));
    // A layer with an end moves: its part of the picture, frame by frame over the stretch.
    let g = v.graph(&moving, "a", "b", "t", (1920, 1080), 5.0, 30.0);
    assert!(
        g.contains("perspective=x0='clip((")
            && g.contains("eval=frame")
            && g.contains("(((in/30.0000)-0.0000)/5.0000)")
    );
    assert!(g.ends_with("overlay=0:0[b]"));
    // Points between: there by then, and held after the last when there is no end.
    moving[0].end = None;
    let key = |at, x| Key {
        at,
        from: Rect {
            x,
            y: 0.0,
            w: 0.35,
            h: 0.5,
        },
        to: None,
        ease: None,
        rotate: None,
        bright: None,
        sat: None,
    };
    moving[0].keys = vec![key(0.4, 0.1)];
    let g = v.graph(&moving, "a", "b", "t", (1920, 1080), 5.0, 30.0);
    assert!(g.contains(
        "if(gte((in/30.0000),2.0000),0.1000,(0.0000+(0.1000)*(((in/30.0000)-0.0000)/2.0000)"
    ));
    // What is drawn between its points is what one frame of it is taken from.
    let path = moving[0].path();
    let x: Vec<_> = (path.iter())
        .map(|p| seq::keys::Pt {
            at: p.at,
            v: p.from.x,
            ease: p.ease,
        })
        .collect();
    for p in (0..50).map(|i| f64::from(i) / 49.0) {
        let there = seq::keys::value(&x, p).unwrap();
        assert!((moving[0].at(p).from.x - there).abs() < 1e-9);
    }
    // Its place moves, it turns, it fades, and it gets there at one speed.
    moving[0].keys = vec![Key {
        to: Some(Rect {
            x: 0.5,
            y: 0.0,
            w: 0.5,
            h: 0.325,
        }),
        ease: Some(Ease::Linear),
        rotate: Some(10.0),
        sat: Some(0.0),
        ..key(1.0, 0.0)
    }];
    moving[0].fade_in = 0.5;
    let g = v.graph(&moving, "a", "b", "t", (1920, 1080), 5.0, 30.0);
    assert!(g.contains(
        "saturation='if(lt(t,0.0000),1.0000,if(gte(t,5.0000),0.0000,(1.0000+(-1.0000)*((t-0.0000)/5.0000))))'"
    ));
    assert!(
        g.contains(",format=yuva420p,rotate='(if(lt(t,0.0000),0.0000,if(gte(t,5.0000),10.0000,")
    );
    assert!(
        g.contains(",fade=t=in:st=0:d=0.500:alpha=1,scale=w='2*trunc((if(lt(t,0.0000),1.0000,")
    );
    assert!(g.contains("overlay=x='(if(lt(t,0.0000),0.0000,") && g.ends_with(":eval=frame[b]"));
    let own = v.graph(&v.layers[..1], "a", "b", "t", (1920, 1080), 5.0, 30.0);
    assert!(own.starts_with("[a]split=2[tb][tl0];") && own.ends_with("overlay=0:0[b]"));
}

fn timeline() -> Timeline {
    Timeline {
        people: Vec::new(),
        langs: Default::default(),
        own: Default::default(),
        duration: 600.0,
        fps: 30.0,
        words: vec![word("hello", 10.1, 10.5), word("there", 10.6, 19.8)],
        redacted: vec![(100.0, 160.0)],
        dead: vec![(300.0, 400.0)],
        ends: Default::default(),
    }
}

#[test]
fn upload_text_has_what_is_pasted_and_leaves_out_what_is_empty() {
    let mut it = item("s1", Kind::Short, &[(0.0, 5.0, 1.0)]);
    it.title = "A title ".into();
    it.tags = vec!["exit-codes".into(), "c".into()];
    it.notes = Some("for me alone".into());
    assert_eq!(
        upload_text(&it),
        "Title
A title

Tags
exit-codes, c

Hashtags
#exitcodes #c
"
    );
}

#[test]
fn a_picked_layer_shows_only_in_the_stretches_that_name_it() {
    let rect = serde_json::json!({"x": 0, "y": 0, "w": 1, "h": 1});
    let item: Item = serde_json::from_value(serde_json::json!({
        "id": "1", "kind": "short", "title": "t", "slug": "t",
        "ranges": [{"start": 0, "end": 1, "with": [1]}, {"start": 2, "end": 3}],
        "vertical": {"layers": [
            {"name": "screen", "from": rect, "to": rect},
            {"name": "camera", "from": rect, "to": rect, "id": 1, "picked": true}
        ]}
    }))
    .unwrap();
    let names = |i| -> Vec<String> {
        let (_, shown) = item.framing(i).unwrap();
        shown.into_iter().map(|l| l.name).collect()
    };
    assert_eq!(names(0), ["screen", "camera"]);
    assert_eq!(names(1), ["screen"]);
    // With every layer picked for other stretches, a stretch is the plain frame.
    let mut alone = item.clone();
    alone.vertical.as_mut().unwrap().layers.remove(0);
    let (v, shown) = alone.framing(1).unwrap();
    assert!(v.plain && shown.is_empty());
}

#[test]
fn a_stretch_with_layers_of_its_own_becomes_picked_layers() {
    let rect = serde_json::json!({"x": 0, "y": 0, "w": 1, "h": 1});
    let layer = |name: &str| serde_json::json!({"name": name, "from": rect, "to": rect});
    let mut list = Suggestions {
        schema_version: 1,
        session: "s".into(),
        generated_by: None,
        generated_at: None,
        items: vec![
            serde_json::from_value(serde_json::json!({
                "id": "1", "kind": "short", "title": "t", "slug": "t",
                "ranges": [
                    {"start": 0, "end": 1},
                    {"start": 2, "end": 3, "layers": [layer("screen"), layer("zoom")]},
                    {"start": 4, "end": 5}
                ],
                "vertical": {"layers": [layer("screen"), layer("camera")]}
            }))
            .unwrap(),
        ],
    };
    let before: Vec<Vec<String>> = (0..3).map(|i| names(&list.items[0], i)).collect();
    one_framing(&mut list);
    let item = &list.items[0];
    assert!(item.ranges.iter().all(|r| r.layers.is_empty()));
    let after: Vec<Vec<String>> = (0..3).map(|i| names(item, i)).collect();
    assert_eq!(before, after);
    assert_eq!(after[1], ["screen", "zoom"]);
    // The screen is in every stretch: it is not picked. The two others are.
    let v = item.vertical.as_ref().unwrap();
    let picked: Vec<_> = v
        .layers
        .iter()
        .map(|l| (l.name.as_str(), l.picked))
        .collect();
    assert_eq!(
        picked,
        [("screen", false), ("camera", true), ("zoom", true)]
    );
}

fn names(item: &Item, i: usize) -> Vec<String> {
    let (_, shown) = item.framing(i).unwrap();
    shown.into_iter().map(|l| l.name).collect()
}

fn item(id: &str, kind: Kind, ranges: &[(f64, f64, f64)]) -> Item {
    Item {
        caption_who: None,
        caption_lang: None,
        caption_strong: Vec::new(),
        id: id.into(),
        kind,
        title: "t".into(),
        slug: format!("item-{}", id.to_lowercase()),
        hook: None,
        description: None,
        tags: vec![],
        ranges: ranges
            .iter()
            .map(|&(start, end, speed)| Range {
                start,
                end,
                speed,
                session: None,
                label: None,
                layers: Vec::new(),
                with: Vec::new(),
                exact_start: false,
                exact_end: false,
            })
            .collect(),
        evidence: vec![],
        keys_overlay: true,
        captions: true,
        caption_skin: None,
        caption_highlight: None,
        caption_place: None,
        caption_words: None,
        caption_tune: None,
        keys_tune: None,
        keys_skin: None,
        keys_place: None,
        confidence: None,
        notes: None,
        vertical: None,
        grade: None,
        stage: None,
    }
}

fn run_check(items: Vec<Item>) -> Vec<Checked> {
    let s = Suggestions {
        schema_version: 1,
        session: "s".into(),
        generated_by: None,
        generated_at: None,
        items,
    };
    check(&s, "s", &timeline(), &config::Render::default())
}

#[test]
fn snaps_to_words_then_pads_but_not_into_redaction() {
    let c = &run_check(vec![item(
        "1",
        Kind::Clip,
        &[(10.0, 20.0, 1.0), (160.1, 170.0, 1.0)],
    )])[0];
    assert!(c.errors.is_empty(), "{:?}", c.errors);
    // 10.0 snaps to 10.1 then pads 250 ms; 20.0 snaps to 19.8 then pads 400 ms.
    assert_eq!((c.cuts[0].start, c.cuts[0].end), (9.85, 20.2));
    // Padding stops at the end of the redacted segment.
    assert_eq!(c.cuts[1].start, 160.0);
    assert_eq!(c.cuts[1].suggested, [160.1, 170.0]);

    // Back-to-back ranges meet at the boundary, not padded over it.
    let c = &run_check(vec![item(
        "2",
        Kind::Topic,
        &[(200.0, 220.0, 1.0), (220.0, 230.0, 4.0)],
    )])[0];
    assert_eq!((c.cuts[0].end, c.cuts[1].start), (220.0, 220.0));
    assert_eq!((c.cuts[0].start, c.cuts[1].end), (199.75, 230.4));

    // An edge set by ear stays where it was put; the other is still moved and padded.
    let mut by_ear = item("3", Kind::Clip, &[(10.0, 20.0, 1.0)]);
    by_ear.ranges[0].exact_end = true;
    let c = &run_check(vec![by_ear])[0];
    assert_eq!((c.cuts[0].start, c.cuts[0].end), (9.85, 20.0));
}

#[test]
fn rejects_redaction_bad_ranges_long_shorts_and_duplicates() {
    let checked = run_check(vec![
        item("1", Kind::Clip, &[(90.0, 110.0, 1.0)]),
        item("2", Kind::Clip, &[(50.0, 40.0, 1.0), (590.0, 700.0, 1.0)]),
        item("3", Kind::Short, &[(200.0, 400.0, 1.0)]),
        item("4", Kind::Short, &[(200.0, 270.0, 1.0)]),
        item("4", Kind::Clip, &[(300.0, 400.0, 1.0)]),
    ]);
    assert!(checked[0].errors[0].contains("redacted"));
    assert_eq!(checked[1].errors.len(), 2);
    assert!(checked[2].errors[0].contains("over 180"));
    assert!(checked[3].errors.is_empty() && checked[3].warnings[0].contains("short_max_s"));
    assert!(checked[4].errors[0].contains("duplicate id"));
    assert!(checked[4].warnings[0].contains("dead air"));
}

#[test]
fn atempo_chains_stay_in_range() {
    assert_eq!(atempo(1.0), Vec::<f64>::new());
    assert_eq!(atempo(4.0), vec![2.0, 2.0]);
    assert_eq!(atempo(3.0), vec![2.0, 1.5]);
    assert_eq!(atempo(0.5), vec![0.5]);
}
