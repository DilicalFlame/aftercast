use super::*;

#[test]
fn plan_lines_and_project_branches() {
    assert_eq!(
        plan_line("diaries/time: hourglass sand"),
        ("diaries/time".into(), "hourglass sand".into())
    );
    assert_eq!(
        plan_line("City at night"),
        ("city-at-night".into(), "City at night".into())
    );
    let tmp = tempfile::tempdir().unwrap();
    assert!(project_branches(tmp.path()).is_empty());
    set_project_branches(tmp.path(), &["b".into(), "a".into(), "b".into()]).unwrap();
    assert_eq!(project_branches(tmp.path()), ["a", "b"]);
}

#[test]
fn files_come_in_and_change_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let home = Home::new(tmp.path().join("home"));
    std::fs::create_dir_all(library_dir(&home)).unwrap();
    let mine = tmp.path().join("sea.jpg");
    std::fs::write(&mine, b"1").unwrap();
    let cat = open(&home).unwrap();
    let files = [mine.clone(), tmp.path().join("none.txt")];
    assert_eq!(bring(&home, &cat, &files, "nature/sea").unwrap(), 1);
    assert_eq!(bring(&home, &cat, &files, "nature/sea").unwrap(), 1);
    assert!(mine.is_file(), "it is copied, not taken");
    let all = cat.list().unwrap();
    assert_eq!(all.len(), 2, "the second one beside the first");
    move_to(&home, &cat, all[0].id, "calm").unwrap();
    let moved = cat.get(all[0].id).unwrap().unwrap();
    assert!(moved.branch == "calm" && moved.path.is_file() && !all[0].path.exists());
    for bad in ["", "..", "a/../b", "C:/x", "/x", "a//b"] {
        assert!(branch_name(bad).is_err(), "{bad}");
        assert!(move_to(&home, &cat, all[1].id, bad).is_err());
    }
}

#[test]
fn a_fetch_knows_what_is_in_the_trash() {
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path().join(".trash/ideas/fire");
    std::fs::create_dir_all(&t).unwrap();
    std::fs::write(t.join(format!("openverse-{}.jpg", file_id("ab/c"))), b"").unwrap();
    std::fs::write(t.join("freesound-9.mp3"), b"").unwrap();
    let thrown = trashed(tmp.path(), Source::OpenverseImages);
    assert!(thrown.contains(&file_id("ab/c")));
    assert_eq!(thrown.len(), 1);
}

#[test]
fn delete_keeps_to_the_roots_and_tidy_follows_the_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let home = Home::new(tmp.path());
    let mut cat = open(&home).unwrap();
    let lib = library_dir(&home);
    std::fs::create_dir_all(lib.join("rain")).unwrap();
    std::fs::write(lib.join("rain/a.jpg"), "x").unwrap();
    std::fs::write(lib.join("rain/b.jpg"), "x").unwrap();
    assert_eq!(tidy(&home, &mut cat).unwrap(), (0, 2));
    let outside = cat
        .add(&NewAsset {
            path: tmp.path().join("elsewhere.jpg"),
            kind: "image".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(delete(&home, &mut cat, outside).is_err());
    let a = cat
        .list()
        .unwrap()
        .into_iter()
        .find(|a| a.path.ends_with("a.jpg"))
        .unwrap();
    delete(&home, &mut cat, a.id).unwrap();
    assert!(!lib.join("rain/a.jpg").exists());
    assert!(lib.join(".trash/rain/a.jpg").exists()); // a slip is undone by moving it back
    // b.jpg deleted by hand, c.jpg put in by hand.
    std::fs::remove_file(lib.join("rain/b.jpg")).unwrap();
    std::fs::write(lib.join("rain/c.jpg"), "x").unwrap();
    assert_eq!(
        tidy(&home, &mut cat).unwrap(),
        (2, 1),
        "b.jpg and elsewhere.jpg go"
    );
    assert_eq!(cat.list().unwrap()[0].branch, "rain");
}
