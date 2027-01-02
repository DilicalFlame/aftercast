//! What a change needs to have listened to: the ways a song can be made to fit, the beats
//! pictures are put on, and what kind of sound is put in.

use super::*;
use ac_render::listen::{self, Heard, Kind};
use ac_render::seq::{Media, Sequence, TrackKind};

/// Less sure than this, a kind is not written down: the panel still shows it as a guess.
const SURE: f64 = 0.6;
/// A rate this near to 1 was set by an earlier fit, not by the owner.
const HAIR: f64 = 0.035;

/// Fills in what `what` leaves to who can listen.
pub(super) fn listened(
    home: &Home,
    ctx: &mut Ctx,
    seq: &Sequence,
    bench: &Bench,
    what: &mut Do,
) -> Words<()> {
    match what {
        Do::Song {
            id,
            length,
            nth,
            way: way @ None,
        } => {
            let first = ops::song(seq, id)?[0].clone();
            let m = plays(home, ctx, seq, &first)?;
            let heard = listen::listen(ctx, &m.path)?;
            let own = match (first.rate() - 1.0).abs() < HAIR {
                true => 1.0,
                false => first.rate(),
            };
            let pace = m.read.pace;
            let ways = listen::fit(&heard, m.at(first.from), *length * own * pace)?;
            let mut one = ways[*nth % ways.len()].clone();
            for t in one.parts.iter_mut().flatten() {
                *t = (*t - m.from) / pace;
            }
            one.rate *= own;
            *way = Some(one);
        }
        Do::Beats { ids, every, beats } if beats.is_empty() => {
            let starts = seq.clips.iter().filter(|c| ids.contains(&c.id));
            let at = starts.map(|c| bench.edit(c.start)).fold(f64::MAX, f64::min);
            *beats = under(home, ctx, seq, bench, at, *every)?;
        }
        Do::Add { what, .. } | Do::Insert { what, .. } | Do::Overwrite { what, .. }
            if what.heard.is_none() && what.kind.as_deref() == Some("audio") =>
        {
            let mut c = Clip::new("new", "", 0.0, 0.0);
            (c.asset, c.file) = (what.asset, what.file.clone());
            // What cannot be listened to is put in all the same.
            let heard = plays(home, ctx, seq, &c).and_then(|m| listen::listen(ctx, &m.path));
            what.heard = heard.ok().filter(|h| h.sure >= SURE).map(|h| h.kind);
        }
        _ => {}
    }
    Ok(())
}

/// What was heard of the file a clip plays, and how it is read.
pub fn heard(home: &Home, ctx: &mut Ctx, id: &str) -> Words<(Heard, Media)> {
    let seq = seq::load(&ctx.place)?;
    let c = seq.clips.iter().find(|c| c.id == id);
    let m = plays(home, ctx, &seq, c.ok_or("That clip is gone")?)?;
    Ok((listen::listen(ctx, &m.path)?, m))
}

fn plays(home: &Home, ctx: &Ctx, seq: &Sequence, c: &Clip) -> Words<Media> {
    let mut one = seq.clone();
    one.clips = vec![c.clone()];
    let found = board_cmd::media(home, &ctx.dir, &one).remove(&c.id);
    found.ok_or_else(|| "The clip's file is not there".into())
}

/// The beats of the music that is heard at `at`, in seconds of the edit.
fn under(
    home: &Home,
    ctx: &mut Ctx,
    seq: &Sequence,
    bench: &Bench,
    at: f64,
    every: Every,
) -> Words<Vec<f64>> {
    let heard =
        |id: &str| (seq.tracks.iter()).any(|t| t.id == id && t.kind == TrackKind::Audio && !t.off);
    let here = |c: &&Clip| bench.edit(c.start) <= at + 0.5 && bench.edit(c.end) > at;
    let mut on: Vec<&Clip> = seq.clips.iter().filter(|c| heard(&c.track)).collect();
    on.retain(|c| here(c) && c.sound.is_none_or(|k| k == Kind::Music));
    // What is known to be music first, then the longest.
    on.sort_by(|a, b| {
        let of = |c: &Clip| (c.sound.is_some(), c.end - c.start);
        of(b).partial_cmp(&of(a)).expect("numbers")
    });
    for c in on {
        let m = plays(home, ctx, seq, c)?;
        let Ok(h) = listen::listen(ctx, &m.path) else {
            continue;
        };
        if h.beats.len() < 4 {
            continue;
        }
        let mut all: Vec<f64> = Vec::new();
        for part in ops::song(seq, &c.id)? {
            all.extend(beats_of(part, bench, &m, &h, every));
        }
        all.sort_by(f64::total_cmp);
        all.dedup_by(|a, b| *a - *b < 0.15); // where two parts cross, both have it
        return Ok(all);
    }
    Err("There is no music with a beat under them".into())
}

/// The beats a clip plays, in seconds of the edit.
fn beats_of(c: &Clip, bench: &Bench, m: &Media, h: &Heard, every: Every) -> Vec<f64> {
    let (on, off) = (bench.edit(c.start), bench.edit(c.end));
    let (step, first) = match every {
        Every::Beat => (1, 0),
        Every::Second => (2, h.first % 2),
        Every::Bar => (h.meter.max(1), h.first),
    };
    let beats = h.beats.iter().skip(first).step_by(step);
    let beats: Vec<f64> = beats.map(|t| (t - m.from) / m.read.pace).collect();
    let round = h.length / m.read.pace;
    let mut out = Vec::new();
    for n in 0.. {
        let from = on + c.shown_at(round * f64::from(n));
        if from >= off || (n > 0 && !c.repeat) || round < 0.5 {
            break;
        }
        let at = beats.iter().map(|t| from + t / c.rate());
        out.extend(at.filter(|t| *t >= on - 0.001 && *t < off));
    }
    out
}
