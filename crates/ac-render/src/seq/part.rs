//! The timeline as a part of the video has it: a short cut from the middle of a clip begins in
//! the middle of that clip.

use super::*;

/// The timeline for a video that plays `plan`, where the whole edit plays `full`: each clip in
/// pieces, one for each stretch that stands together, going on where the edit has it.
pub(super) fn parted(seq: &Sequence, full: &[Seg], recorded: f64, plan: &[Seg]) -> Sequence {
    let b = ops::Bench {
        plan: full,
        recorded,
        source: &|_| None,
    };
    // Each run of stretches that follow each other in the edit, in seconds of the recording.
    let mut runs: Vec<(f64, f64)> = Vec::new();
    for s in plan {
        match runs.last_mut() {
            Some(r) if (b.edit(s.start) - b.edit(r.1)).abs() < 0.03 && s.start >= r.1 - 0.03 => {
                r.1 = s.end;
            }
            _ => runs.push((s.start, s.end)),
        }
    }
    let whole = |r: &(f64, f64)| b.edit(r.0) < 0.03 && b.edit(r.1) > b.length(seq) - 0.03;
    if runs.len() == 1 && whole(&runs[0]) {
        return seq.clone();
    }
    let piece = |c: &Clip, &(from, to): &(f64, f64)| {
        let (a, z) = (b.edit(c.start), b.edit(c.end));
        let (x, y) = (b.edit(from), b.edit(to));
        if z.min(y) - a.max(x) < 0.02 {
            return None;
        }
        let mut p = c.clone();
        if x > a + 0.001 {
            let gone = x - a;
            (p.start, p.from) = (from, crate::round_ms(c.source_at(gone)));
            (p.into, p.fade_in) = (None, 0.0);
            p.keys.moved(&[], |t| crate::round_ms(t - gone));
        }
        if y < z - 0.001 {
            (p.end, p.out, p.fade_out) = (to, None, 0.0);
        }
        Some(p)
    };
    let clips = seq.clips.iter();
    Sequence {
        clips: clips
            .flat_map(|c| runs.iter().filter_map(move |r| piece(c, r)))
            .collect(),
        ..seq.clone()
    }
}

/// The timeline worked on, for a video of `plan`.
pub(super) fn for_plan(ctx: &mut Ctx, plan: &[Seg]) -> Result<Sequence> {
    let seq = load(&ctx.place)?.sounded();
    let full = edit::plan_for(ctx)?;
    Ok(parted(&seq, &full, edit::duration(ctx)?, plan))
}

#[test]
fn a_short_from_the_middle_of_a_clip_begins_there() {
    let seg = |start: f64, end: f64| Seg {
        start,
        end,
        speed: 1.0,
    };
    let clip = |id: &str, start: f64, end: f64| Clip {
        from: 2.0,
        fade_in: 0.5,
        ..Clip::new(id, "v1", start, end)
    };
    let seq = Sequence {
        clips: vec![clip("c1", 5.0, 25.0), clip("c2", 30.0, 32.0)],
        ..Sequence::default()
    };
    // 10 to 15 are cut out of the edit: at 20 the clip has played ten seconds, not fifteen.
    let full = [seg(0.0, 10.0), seg(15.0, 40.0)];
    assert_eq!(parted(&seq, &full, 40.0, &full), seq);
    let short = parted(&seq, &full, 40.0, &[seg(20.0, 22.0), seg(24.0, 31.0)]);
    let got: Vec<_> = (short.clips.iter())
        .map(|c| (c.start, c.end, c.from))
        .collect();
    assert_eq!(
        got,
        [(20.0, 22.0, 12.0), (24.0, 25.0, 16.0), (30.0, 31.0, 2.0)]
    );
    assert_eq!(short.clips[0].fade_in, 0.0);
    assert_eq!(short.clips[2].fade_in, 0.5);
}
