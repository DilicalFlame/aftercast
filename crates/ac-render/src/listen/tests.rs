use super::*;

const TAU: f32 = std::f32::consts::TAU;

/// Strokes at `times`, each a short ring of `hertz`.
fn strokes(length: f64, times: &[(f64, f32, f32)]) -> Vec<f32> {
    let mut pcm = vec![0.0_f32; (length * RATE as f64) as usize];
    for (t, hertz, loud) in times {
        let from = (t * RATE as f64).round() as usize;
        for i in 0..RATE / 8 {
            let s = i as f32 / RATE as f32;
            if let Some(v) = pcm.get_mut(from + i) {
                *v += loud * (-s * 30.0).exp() * (TAU * hertz * s).sin();
            }
        }
    }
    pcm
}

#[test]
fn a_click_track_gives_its_beats() {
    for bpm in [120.0, 93.0, 140.0] {
        let gap = 60.0 / bpm;
        let times: Vec<_> = (0..60)
            .map(|i| (0.37 + f64::from(i) * gap, 1000.0, 0.6))
            .collect();
        let h = heard(&strokes(0.37 + 60.0 * gap, &times));
        assert!((h.bpm - bpm).abs() < 1.0, "{bpm}: {}", h.bpm);
        let near = |b: &f64| {
            let off = times.iter().map(|t| (t.0 - b).abs());
            off.fold(9.0, f64::min)
        };
        let worst = h.beats.iter().map(near).fold(0.0, f64::max);
        assert!(
            h.beats.len() >= 58 && worst < 0.01,
            "{bpm}: {} beats, {worst} off",
            h.beats.len()
        );
        for w in h.beats.windows(2) {
            assert!((w[1] - w[0] - gap).abs() < 0.01, "{bpm}: {:?}", w);
        }
    }
}

const NOTES: [i32; 16] = [0, 5, 7, 0, 9, 5, 7, 2, 5, 7, 4, 9, 5, 7, 0, 0];

/// The note bar `bar` stands on, in a song of 100 at 120: a verse of eight, a chorus of eight,
/// again and again, with a beginning and an ending of their own.
fn root(bar: i64) -> i32 {
    match bar {
        0..4 => 3,
        96.. => 10,
        _ => NOTES[(bar as usize - 4) % 16],
    }
}

fn song() -> Vec<f32> {
    let note = |n: i32| 220.0 * 2_f32.powf(n as f32 / 12.0);
    let mut all = Vec::new();
    for bar in 0..100 {
        for beat in 0..4 {
            let t = (bar * 4 + beat) as f64 * 0.5;
            for (up, loud) in [(0, 0.2), (4, 0.15), (7, 0.15), (12, 0.1)] {
                all.push((t, note(root(bar) + up), loud));
                all.push((t + 0.25, note(root(bar) + up), loud * 0.5));
            }
            if beat == 0 {
                all.push((t, 70.0, 0.5));
            }
        }
    }
    strokes(202.0, &all)
}

#[test]
fn a_song_is_made_shorter_and_longer_at_bars_that_are_alike() {
    let h = heard(&song());
    assert_eq!(
        (h.meter, h.kind),
        (4, Kind::Music),
        "{} {}",
        h.first,
        h.sure
    );
    assert!(
        (h.beats[h.first] % 2.0).abs() < 0.05,
        "a bar begins at {}",
        h.beats[h.first]
    );
    for length in [95.0, 61.3, 290.0, 106.0, 138.0, 298.0] {
        let ways = fit(&h, 0.0, length).unwrap();
        for w in &ways {
            let plays: f64 = w.parts.iter().map(|p| p[1] - p[0]).sum();
            assert!((plays / w.rate - length).abs() < 0.1, "{length}: {w:?}");
            assert!((w.rate - 1.0).abs() <= 0.03);
            assert_eq!((w.parts[0][0], w.parts.last().unwrap()[1]), (0.0, h.length));
        }
        // The best of them goes on with the bar that would have come, and where a whole verse
        // and chorus can go, in the same place of them.
        let best = &ways[0];
        let bar = |t: f64| (t / 2.0).round() as i64;
        let whole = (bar(length) - 101) % 16 == 0;
        for (a, b) in best.parts.iter().zip(&best.parts[1..]) {
            let (x, y) = (bar(a[1]), bar(b[0]));
            assert_eq!(root(x), root(y), "{length}: {best:?}");
            assert!(!whole || (x - y) % 16 == 0, "{length}: {best:?}");
        }
        assert!(ways.len() == 3, "{length}: {}", ways.len());
    }
    assert!(fit(&h, 0.0, 10.0).is_err());
}

#[test]
fn rain_and_a_door_are_not_music() {
    let mut seed = 7_u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed as f32 / u32::MAX as f32 - 0.5
    };
    let rain: Vec<f32> = (0..RATE * 20).map(|_| 0.1 * noise()).collect();
    assert_eq!(heard(&rain).kind, Kind::Room);
    assert!(heard(&rain).beats.is_empty());
    let door: Vec<f32> = (0..RATE)
        .map(|i| (-(i as f32) / 2000.0).exp() * noise())
        .collect();
    assert_eq!(heard(&door).kind, Kind::Effect);
    assert_eq!(heard(&[]).beats.len(), 0);
}

#[test]
#[ignore = "by hand: LISTEN=a folder of wavs"]
fn a_folder() {
    for f in fs::read_dir(std::env::var("LISTEN").unwrap())
        .unwrap()
        .flatten()
    {
        let b = fs::read(f.path()).unwrap();
        let pcm: Vec<f32> = b
            .chunks_exact(2)
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
            .collect();
        let h = heard(&pcm);
        println!(
            "{:?} {} {:?} {:.2} bpm {} beats {}",
            f.file_name(),
            h.length as u32,
            h.kind,
            h.sure,
            h.bpm,
            h.beats.len()
        );
    }
}
