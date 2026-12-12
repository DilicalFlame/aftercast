//! Drawings: shapes and paths, merged as Figma's boolean operations merge them, into a
//! picture with a clear background. The editor's canvas and `aftercast shape` both draw
//! through here, so what one shows the other makes.

use std::f64::consts::{PI, TAU};
use std::io::Write as _;

use serde::{Deserialize, Serialize};

/// How a drawing is written, for people and for Claude.
pub const HELP: &str = r##"A drawing is JSON: {"w":800,"h":600,"shapes":[...]}. Sizes are in pixels of a
frame 1920 wide. Shapes are drawn in order, each onto what the ones before made:
  "op": "union" (on top, the default), "subtract" (cuts it out), "intersect" (keeps what
        both cover), "exclude" (keeps what one of the two covers)
  "type": "rect"     x y w h, "r": corner radius
          "ellipse"  x y w h
          "polygon"  x y w h, "sides": 3 and up (a triangle, a hexagon)
          "star"     x y w h, "points": 5, "inner": 0.4 (inner radius, of the outer)
          "line"     "from": [x,y], "to": [x,y], "width"
          "path"     "d": SVG path data (M L H V C Q Z, absolute or relative)
  "fill": "#rrggbb" or "#rrggbbaa" (default white); "gradient": ["#..","#.."] with
  "angle": degrees (0 left to right, 90 top to bottom) instead of one colour
  "stroke": width in pixels: the outline alone is drawn (rect, ellipse, polygon, star, path)
  "outline": "#rrggbb" with "outline_width": an outline over the fill
  "rotate": degrees clockwise about the shape's middle
  A "group" is a drawing of its own, merged as one: x y w h is where it goes, "view": [w,h]
  the size its "shapes" were written at. Subtracting inside it cuts only its own shapes.
Example, a ring with a bite out of it:
{"w":400,"h":400,"shapes":[{"type":"ellipse","x":0,"y":0,"w":400,"h":400,"fill":"#ff5c5c"},
 {"type":"ellipse","x":60,"y":60,"w":280,"h":280,"op":"subtract"},
 {"type":"rect","x":200,"y":0,"w":200,"h":200,"op":"subtract"}]}"##;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    #[default]
    Union,
    Subtract,
    Intersect,
    Exclude,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    #[serde(rename = "type")]
    pub kind: String,
    pub op: Op,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub r: f64,
    pub sides: u32,
    pub points: u32,
    pub inner: f64,
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub width: f64,
    pub d: String,
    pub fill: String,
    pub gradient: Vec<String>,
    pub angle: f64,
    pub stroke: f64,
    /// An outline drawn over the fill, in this colour and width.
    pub outline: String,
    pub outline_width: f64,
    pub rotate: f64,
    pub view: [f64; 2],
    pub shapes: Vec<Shape>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Drawing {
    pub w: u32,
    pub h: u32,
    pub shapes: Vec<Shape>,
}

type Point = [f64; 2];
/// Outlines to fill; each closes on itself.
type Outlines = Vec<Vec<Point>>;

fn arc(out: &mut Vec<Point>, c: Point, r: Point, from: f64, to: f64, steps: usize) {
    for i in 0..=steps {
        let a = from + (to - from) * i as f64 / steps as f64;
        out.push([c[0] + r[0] * a.cos(), c[1] + r[1] * a.sin()]);
    }
}

fn outlines(s: &Shape) -> Result<Outlines, String> {
    let (x, y, w, h) = (s.x, s.y, s.w, s.h);
    let c = [x + w / 2.0, y + h / 2.0];
    let half = [w / 2.0, h / 2.0];
    let mut one = Vec::new();
    match s.kind.as_str() {
        "rect" => {
            let r = s.r.clamp(0.0, w.min(h) / 2.0);
            if r > 0.0 {
                let n = 24;
                arc(&mut one, [x + w - r, y + r], [r, r], -PI / 2.0, 0.0, n);
                arc(&mut one, [x + w - r, y + h - r], [r, r], 0.0, PI / 2.0, n);
                arc(&mut one, [x + r, y + h - r], [r, r], PI / 2.0, PI, n);
                arc(&mut one, [x + r, y + r], [r, r], PI, PI * 1.5, n);
            } else {
                one = vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
            }
        }
        "ellipse" => arc(&mut one, c, half, 0.0, TAU, 180),
        "polygon" => {
            let n = s.sides.clamp(3, 180);
            for i in 0..n {
                let a = TAU * f64::from(i) / f64::from(n) - PI / 2.0;
                one.push([c[0] + half[0] * a.cos(), c[1] + half[1] * a.sin()]);
            }
        }
        "star" => {
            let n = if s.points == 0 {
                5
            } else {
                s.points.clamp(3, 90)
            };
            let inner = if s.inner > 0.0 { s.inner } else { 0.42 };
            for i in 0..n * 2 {
                let a = PI * f64::from(i) / f64::from(n) - PI / 2.0;
                let k = if i % 2 == 0 { 1.0 } else { inner };
                one.push([c[0] + half[0] * k * a.cos(), c[1] + half[1] * k * a.sin()]);
            }
        }
        "line" => return Ok(vec![segment(s.from, s.to, s.width.max(1.0))]),
        "path" => return path(&s.d),
        other => return Err(format!("no shape called {other:?}")),
    }
    Ok(vec![one])
}

/// A line of some width with round ends, as one outline.
fn segment(a: Point, b: Point, width: f64) -> Vec<Point> {
    let r = width / 2.0;
    let along = (b[1] - a[1]).atan2(b[0] - a[0]);
    let mut out = Vec::new();
    arc(&mut out, b, [r, r], along - PI / 2.0, along + PI / 2.0, 12);
    arc(&mut out, a, [r, r], along + PI / 2.0, along + PI * 1.5, 12);
    out
}

/// SVG path data: M L H V C Q Z, upper case from the corner, lower case from where it is.
fn path(d: &str) -> Result<Outlines, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    for ch in d.chars() {
        let number = ch.is_ascii_digit() || ch == '.';
        let exp = ch == 'e' && !word.is_empty();
        let sign = (ch == '-' || ch == '+') && (word.is_empty() || word.ends_with('e'));
        // "1.5.5" is two numbers, and so is "1-2".
        let second_dot = ch == '.' && word.contains('.');
        if (number && !second_dot) || exp || sign {
            word.push(ch);
            continue;
        }
        if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if second_dot || ch == '-' || ch == '+' {
            word.push(ch);
        } else if ch.is_ascii_alphabetic() {
            words.push(ch.to_string());
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    let mut out: Outlines = Vec::new();
    let mut one: Vec<Point> = Vec::new();
    let (mut at, mut start) = ([0.0, 0.0], [0.0, 0.0]);
    let mut i = 0;
    let mut command = ' ';
    while i < words.len() {
        if words[i].starts_with(|c: char| c.is_ascii_alphabetic()) {
            command = words[i].chars().next().unwrap_or(' ');
            i += 1;
        }
        let rel = command.is_ascii_lowercase();
        let base = if rel { at } else { [0.0, 0.0] };
        let mut num = || -> Result<f64, String> {
            let n = words.get(i).and_then(|w| w.parse().ok());
            i += 1;
            n.ok_or_else(|| format!("path: a number is missing after {command}"))
        };
        match command.to_ascii_uppercase() {
            'M' | 'L' => {
                at = [base[0] + num()?, base[1] + num()?];
                if command.eq_ignore_ascii_case(&'m') {
                    if one.len() > 1 {
                        out.push(std::mem::take(&mut one));
                    }
                    one.clear();
                    start = at;
                    // What follows a move without a letter are lines.
                    command = if rel { 'l' } else { 'L' };
                }
                one.push(at);
            }
            'H' => {
                at = [base[0] + num()?, at[1]];
                one.push(at);
            }
            'V' => {
                at = [at[0], if rel { at[1] } else { 0.0 } + num()?];
                one.push(at);
            }
            'C' | 'Q' => {
                let cubic = command.eq_ignore_ascii_case(&'c');
                let mut p = vec![at];
                for _ in 0..if cubic { 3 } else { 2 } {
                    p.push([base[0] + num()?, base[1] + num()?]);
                }
                for k in 1..=40 {
                    let t = f64::from(k) / 40.0;
                    let mut q = p.clone();
                    while q.len() > 1 {
                        q = q
                            .windows(2)
                            .map(|w| {
                                [
                                    w[0][0] + (w[1][0] - w[0][0]) * t,
                                    w[0][1] + (w[1][1] - w[0][1]) * t,
                                ]
                            })
                            .collect();
                    }
                    one.push(q[0]);
                }
                at = p[p.len() - 1];
            }
            'Z' => {
                at = start;
                one.push(start); // closed: the way back is drawn, when it is stroked
                if one.len() > 1 {
                    out.push(std::mem::take(&mut one));
                }
                one.push(at);
                command = ' ';
            }
            _ => return Err(format!("path: cannot read {command:?}")),
        }
    }
    if one.len() > 1 {
        out.push(one);
    }
    Ok(out)
}

const SUB: usize = 4;

/// How much of each pixel the outlines cover (even-odd), 0 to 1.
fn cover(outlines: &Outlines, w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; w * h];
    let mut cuts = Vec::new();
    for row in 0..h * SUB {
        let y = (row as f64 + 0.5) / SUB as f64;
        cuts.clear();
        for o in outlines {
            for (i, a) in o.iter().enumerate() {
                let b = o[(i + 1) % o.len()];
                if (a[1] <= y) != (b[1] <= y) {
                    cuts.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        let line = &mut out[(row / SUB) * w..(row / SUB + 1) * w];
        for pair in cuts.chunks_exact(2) {
            let (from, to) = (pair[0].clamp(0.0, w as f64), pair[1].clamp(0.0, w as f64));
            let mut px = from.floor() as usize;
            while (px as f64) < to && px < w {
                let part = (to.min(px as f64 + 1.0) - from.max(px as f64)).max(0.0);
                line[px] += (part / SUB as f64) as f32;
                px += 1;
            }
        }
    }
    out
}

fn colour(text: &str) -> Result<[f32; 4], String> {
    let hex = text.trim().trim_start_matches('#');
    let bad = || format!("{text:?} is not a colour (#rrggbb or #rrggbbaa)");
    if !matches!(hex.len(), 6 | 8) || !hex.is_ascii() {
        return Err(bad());
    }
    let mut out = [1.0f32; 4];
    for (i, v) in out.iter_mut().enumerate().take(hex.len() / 2) {
        let byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| bad())?;
        *v = f32::from(byte) / 255.0;
    }
    Ok(out)
}

/// The colour a shape paints at a pixel.
fn paint(s: &Shape, stops: &[[f32; 4]], bounds: [f64; 4], x: f64, y: f64) -> [f32; 4] {
    if stops.len() < 2 {
        return stops[0];
    }
    let [left, top, right, bottom] = bounds;
    let (dx, dy) = (s.angle.to_radians().cos(), s.angle.to_radians().sin());
    let (cx, cy) = ((left + right) / 2.0, (top + bottom) / 2.0);
    let reach = ((right - left) * dx.abs() + (bottom - top) * dy.abs()).max(1.0);
    let t = (((x - cx) * dx + (y - cy) * dy) / reach + 0.5).clamp(0.0, 1.0) as f32;
    let at = t * (stops.len() - 1) as f32;
    let i = (at as usize).min(stops.len() - 2);
    let f = at - i as f32;
    std::array::from_fn(|k| stops[i][k] + (stops[i + 1][k] - stops[i][k]) * f)
}

/// Where a group puts a point of its shapes.
type Put<'a> = &'a dyn Fn(Point) -> Point;

/// Draws `shapes` onto `acc` (premultiplied), each point put by `put`, strokes `k` wider.
fn draw(
    acc: &mut [[f32; 4]],
    shapes: &[Shape],
    (w, h): (usize, usize),
    put: Put,
    k: f64,
    depth: u32,
) -> Result<(), String> {
    for s in shapes {
        if s.kind == "group" {
            if depth > 8 {
                return Err("groups nest too deep".into());
            }
            let [vw, vh] = s.view;
            let (sx, sy) = (
                if vw > 0.0 { s.w / vw } else { 1.0 },
                if vh > 0.0 { s.h / vh } else { 1.0 },
            );
            let (sin, cos) = s.rotate.to_radians().sin_cos();
            let c = [s.x + s.w / 2.0, s.y + s.h / 2.0];
            let inner = |p: Point| {
                let (x, y) = (s.x + p[0] * sx - c[0], s.y + p[1] * sy - c[1]);
                put([c[0] + x * cos - y * sin, c[1] + x * sin + y * cos])
            };
            let mut own = vec![[0f32; 4]; w * h];
            let wider = k * (sx.abs() * sy.abs()).sqrt();
            draw(&mut own, &s.shapes, (w, h), &inner, wider, depth + 1)?;
            for (px, src) in acc.iter_mut().zip(own) {
                merge(px, src, s.op);
            }
            continue;
        }
        let mut shape = outlines(s)?;
        if s.rotate != 0.0 {
            let [left, top, right, bottom] = bounds(&shape);
            let (sin, cos) = s.rotate.to_radians().sin_cos();
            let c = [(left + right) / 2.0, (top + bottom) / 2.0];
            for p in shape.iter_mut().flatten() {
                let (x, y) = (p[0] - c[0], p[1] - c[1]);
                *p = [c[0] + x * cos - y * sin, c[1] + x * sin + y * cos];
            }
        }
        for p in shape.iter_mut().flatten() {
            *p = put(*p);
        }
        let area = bounds(&shape);
        // Each of its edges as a line `wide`, the most of them at a pixel.
        let edges = |wide: f64| {
            let mut mask = vec![0f32; w * h];
            for o in &shape {
                // A path is as open as it was written; the others go all the way round.
                let back = (s.kind != "path").then(|| (o[o.len() - 1], o[0]));
                for (a, b) in o.windows(2).map(|p| (p[0], p[1])).chain(back) {
                    let edge = vec![segment(a, b, wide * k)];
                    for (m, c) in mask.iter_mut().zip(cover(&edge, w, h)) {
                        *m = m.max(c);
                    }
                }
            }
            mask
        };
        let mask = if s.stroke > 0.0 && s.kind != "line" {
            // The outline alone.
            edges(s.stroke)
        } else {
            cover(&shape, w, h)
        };
        let stops = if s.gradient.len() > 1 {
            s.gradient
                .iter()
                .map(|c| colour(c))
                .collect::<Result<Vec<_>, _>>()?
        } else if s.fill.is_empty() {
            vec![[1.0; 4]]
        } else {
            vec![colour(&s.fill)?]
        };
        for (i, (px, m)) in acc.iter_mut().zip(mask).enumerate() {
            let m = m.min(1.0);
            if m <= 0.0 && s.op != Op::Intersect {
                continue;
            }
            let c = paint(s, &stops, area, (i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
            let a = m * c[3];
            merge(px, [c[0] * a, c[1] * a, c[2] * a, a], s.op);
        }
        if !s.outline.is_empty() && s.outline_width > 0.0 && s.op == Op::Union {
            let c = colour(&s.outline)?;
            for (px, m) in acc.iter_mut().zip(edges(s.outline_width)) {
                let a = m.min(1.0) * c[3];
                merge(px, [c[0] * a, c[1] * a, c[2] * a, a], Op::Union);
            }
        }
    }
    Ok(())
}

fn merge(px: &mut [f32; 4], src: [f32; 4], op: Op) {
    let (a, under) = (src[3], px[3]);
    *px = std::array::from_fn(|k| match op {
        Op::Union => src[k] + px[k] * (1.0 - a),
        Op::Subtract => px[k] * (1.0 - a),
        Op::Intersect => px[k] * a,
        Op::Exclude => src[k] * (1.0 - under) + px[k] * (1.0 - a),
    });
}

fn bounds(o: &Outlines) -> [f64; 4] {
    let start = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    o.iter().flatten().fold(start, |b, p| {
        [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ]
    })
}

/// The drawing as RGBA pixels, not premultiplied.
pub fn raster(d: &Drawing) -> Result<Vec<u8>, String> {
    let (w, h) = (d.w as usize, d.h as usize);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return Err(format!("a drawing is 1 to 4096 pixels a side, not {w}x{h}"));
    }
    let mut acc = vec![[0f32; 4]; w * h];
    draw(&mut acc, &d.shapes, (w, h), &|p| p, 1.0, 0)?;
    Ok(acc
        .iter()
        .flat_map(|p| {
            let a = p[3].clamp(0.0, 1.0);
            let un = |v: f32| {
                if a > 0.0 {
                    (v / a * 255.0).round().clamp(0.0, 255.0) as u8
                } else {
                    0
                }
            };
            [un(p[0]), un(p[1]), un(p[2]), (a * 255.0).round() as u8]
        })
        .collect())
}

/// The drawing as a PNG file.
pub fn png(d: &Drawing) -> Result<Vec<u8>, String> {
    let pixels = raster(d)?;
    let mut lines = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    for row in pixels.chunks(d.w as usize * 4) {
        lines
            .write_all(&[0])
            .and_then(|()| lines.write_all(row))
            .map_err(|e| e.to_string())?;
    }
    let lines = lines.finish().map_err(|e| e.to_string())?;
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend(kind);
        out.extend(data);
        out.extend(crc.sum().to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend(d.w.to_be_bytes());
    head.extend(d.h.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]); // 8 bits, RGBA
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &lines);
    chunk(b"IEND", &[]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, op: Op) -> Shape {
        Shape {
            kind: "rect".into(),
            op,
            x,
            w: 6.0,
            h: 6.0,
            ..Shape::default()
        }
    }

    /// Which of the pixels along the middle row are painted.
    fn row(shapes: Vec<Shape>) -> String {
        let d = Drawing {
            w: 10,
            h: 6,
            shapes,
        };
        raster(&d)
            .unwrap()
            .chunks(4)
            .skip(30)
            .take(10)
            .map(|p| if p[3] > 127 { '#' } else { '.' })
            .collect()
    }

    #[test]
    fn shapes_merge_as_their_op_says() {
        let pair = |op| row(vec![square(0.0, Op::Union), square(4.0, op)]);
        assert_eq!(pair(Op::Union), "##########");
        assert_eq!(pair(Op::Subtract), "####......");
        assert_eq!(pair(Op::Intersect), "....##....");
        assert_eq!(pair(Op::Exclude), "####..####");
    }

    #[test]
    fn a_path_is_read_and_a_bad_one_is_refused() {
        let p = path("M0 0 h10 v10 H0z m2,2 l1-1.5.5 0").unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(
            p[0],
            [
                [0.0, 0.0],
                [10.0, 0.0],
                [10.0, 10.0],
                [0.0, 10.0],
                [0.0, 0.0]
            ]
        );
        assert_eq!(p[1], [[2.0, 2.0], [3.0, 0.5], [3.5, 0.5]]);
        assert!(path("M 1").is_err());
        assert!(path("X 1 2").is_err());
        assert!(
            png(&Drawing {
                w: 4,
                h: 4,
                shapes: vec![square(0.0, Op::Union)]
            })
            .unwrap()
            .starts_with(&[0x89, b'P'])
        );
    }
}
