use super::*;

#[test]
fn words_move_to_the_edited_clock() {
    let plan = [
        edit::Seg {
            start: 0.0,
            end: 10.0,
            speed: 1.0,
        },
        edit::Seg {
            start: 20.0,
            end: 30.0,
            speed: 2.0,
        },
    ];
    assert_eq!(edited_at(&plan, 5.0), Some(5.0));
    assert_eq!(edited_at(&plan, 15.0), None, "cut");
    assert_eq!(
        edited_at(&plan, 24.0),
        Some(12.0),
        "10 s in, then 4 s played twice as fast"
    );
    assert_eq!(span(Some("2.5..4")).unwrap(), Some([2.5, 4.0]));
    assert!(span(Some("4..2")).is_err());
}
