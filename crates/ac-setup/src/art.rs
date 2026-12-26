//! What moves at the left of every page: aftercast's ring, its voice around it, and the
//! colour of the page.
use crate::draw::{Canvas, mix};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Hello,
    Place,
    Work,
    Done,
    Leave,
}

/// The ground, what is on it, and the ring: the app's own cards.
fn colours(p: Page) -> [u32; 3] {
    match p {
        Page::Hello => [0x9ed2f0, 0x07242f, 0xbfe3f7],
        Page::Place => [0xf5b0b7, 0x2b0800, 0xf9c6cb],
        Page::Work => [0xffbf3f, 0x2b1b00, 0xffd27a],
        Page::Done => [0x94cfa0, 0x0b2a17, 0xaeddb7],
        Page::Leave => [0xff5b3d, 0x2b0800, 0xff7d61],
    }
}

/// A voice that is never the same twice, from 0 to 1.
fn voice(at: f32, t: f32) -> f32 {
    let said = (t * 1.7 + at * 0.9).sin() * 0.5
        + (t * 2.9 - at * 2.3).sin() * 0.3
        + (t * 4.3 + at * 5.1).sin() * 0.2;
    (0.5 + said * 0.5).clamp(0.0, 1.0).powf(1.4)
}

/// `t` seconds since the start, `on` seconds since this page came, `k` how far the work is.
pub fn draw(c: &Canvas, w: f32, h: f32, s: f32, t: f32, on: f32, was: Page, page: Page, k: f32) {
    let ease = 1.0 - (1.0 - (on / 0.7).min(1.0)).powi(3);
    let (a, b) = (colours(was), colours(page));
    let [ground, ink, light] = [0, 1, 2].map(|i| mix(a[i], b[i], ease));
    c.fill(0.0, 0.0, w, h, ground);

    let (x, y) = (w / 2.0, h * 0.44);
    let busy = page == Page::Work;
    let beat = ((t * if busy { 3.4 } else { 1.9 }).sin() * 0.5 + 0.5).powi(3);
    // The ring leaps as a page comes, and settles.
    let leap = 1.0 + 0.16 * (-on * 3.2).exp() * (on * 11.0).sin();
    let r = 62.0 * s * leap;

    for i in 0..4 {
        let far = (t * 0.16 + i as f32 / 4.0).fract();
        c.ring(
            x,
            y,
            r + (30.0 + far * 190.0) * s,
            (18.0 - far * 12.0) * s,
            light,
            (1.0 - far) * 0.55,
        );
    }
    for i in 0..60 {
        let turn = i as f32 / 60.0;
        let long = (5.0 + 34.0 * voice(turn * TAU * 3.0, t * if busy { 1.7 } else { 1.0 })) * s;
        let (sin, cos) = (turn * TAU + t * 0.12).sin_cos();
        let near = r + 34.0 * s;
        c.line(
            (x + cos * near, y + sin * near),
            (x + cos * (near + long), y + sin * (near + long)),
            3.4 * s,
            ink,
            1.0,
        );
    }

    let turn = t * if busy { 96.0 } else { 22.0 } + 43.0;
    let wide = 33.0 * s * leap;
    if busy {
        c.ring(x, y, r, wide, light, 1.0);
        c.arc(x, y, r, wide, -90.0, 0.1 + 359.8 * k, ink, 1.0);
        let (sin, cos) = turn.to_radians().sin_cos();
        let over = (turn + 90.0) % 360.0 < 360.0 * k; // on what is done, or on what is to come
        c.dot(
            x + cos * r,
            y + sin * r,
            5.0 * s,
            if over { ground } else { ink },
            1.0,
        );
    } else {
        c.arc(x, y, r, wide, turn, 274.0, ink, 1.0);
    }
    c.dot(x, y, (17.0 + 4.0 * beat) * s, ink, 1.0);

    if page == Page::Done {
        for i in 0..34 {
            let f = i as f32;
            let up = (t * (0.13 + (f * 0.37).fract() * 0.14) + (f * 0.618).fract()).fract();
            let sway = (t * 1.6 + f).sin() * 9.0 * s;
            let c1 = [0xffbf3f, 0xf6f5f2, 0xff5b3d, 0x9ed2f0, 0xf5b0b7][i % 5];
            c.dot(
                (f * 0.381).fract() * w + sway,
                h * (1.06 - up * 1.12),
                (3.0 + (f * 0.71).fract() * 4.0) * s,
                c1,
                ease,
            );
        }
    }

    // The app's waves, going by at the foot.
    let step = 9.0 * s;
    let slide = (t * 26.0 * s) % step;
    let first = (t * 26.0 * s / step).floor();
    for i in 0..(w / step) as i32 + 3 {
        let long = (4.0 + 34.0 * voice((first + i as f32) * 0.83, 0.0)) * s;
        let at = i as f32 * step - slide;
        c.line(
            (at, h - 44.0 * s - long / 2.0),
            (at, h - 44.0 * s + long / 2.0),
            3.6 * s,
            ink,
            1.0,
        );
    }
}
