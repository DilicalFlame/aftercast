//! Points: a value that changes over time, for anything that has one (`x`, `y`, `opacity`,
//! `gain`, `pan`). One way to move a thing, for the timeline and for the layers of a short; the
//! page has the same in `app/src/editor/seq/keys.js`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How a value comes to a point from the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ease {
    /// Slow away, slow in.
    #[default]
    Smooth,
    /// At one speed.
    Linear,
    /// Slow away, fast in.
    In,
    /// Fast away, slow in.
    Out,
    /// Not moving until then: a jump.
    Cut,
}

impl Ease {
    /// How far along at `u` (0 to 1) of the way in time.
    pub fn at(self, u: f64) -> f64 {
        match self {
            Self::Smooth => u * u * (3.0 - 2.0 * u),
            Self::Linear => u,
            Self::In => u * u,
            Self::Out => u * (2.0 - u),
            Self::Cut => 0.0,
        }
    }

    /// How far along, in ffmpeg's terms, at `u` (0 to 1) of the way in time.
    fn of(self, u: &str) -> String {
        match self {
            Self::Smooth => format!("{u}*{u}*(3-2*{u})"),
            Self::Linear => u.to_owned(),
            Self::In => format!("{u}*{u}"),
            Self::Out => format!("{u}*(2-{u})"),
            Self::Cut => "0".into(),
        }
    }
}

/// A moment, the value then, and how it comes there. Written `[at, value]`, and with a third
/// where it does not come at one speed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub struct Pt {
    pub at: f64,
    pub v: f64,
    pub ease: Ease,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Written {
    Eased(f64, f64, Ease),
    Plain(f64, f64),
}

impl From<Written> for Pt {
    fn from(w: Written) -> Self {
        match w {
            Written::Plain(at, v) => pt(at, v),
            Written::Eased(at, v, ease) => Self { at, v, ease },
        }
    }
}

impl From<Pt> for Written {
    fn from(p: Pt) -> Self {
        match p.ease {
            Ease::Linear => Self::Plain(p.at, p.v),
            ease => Self::Eased(p.at, p.v, ease),
        }
    }
}

/// A point come to at one speed.
pub fn pt(at: f64, v: f64) -> Pt {
    Pt {
        at,
        v,
        ease: Ease::Linear,
    }
}

/// The value at `t`, held before the first point and after the last; none without points.
pub fn value(points: &[Pt], t: f64) -> Option<f64> {
    let next = points.partition_point(|p| p.at <= t);
    let Some(b) = points.get(next) else {
        return points.last().map(|p| p.v);
    };
    let Some(a) = next.checked_sub(1).map(|i| points[i]) else {
        return Some(b.v);
    };
    let u = (t - a.at) / (b.at - a.at).max(1e-6);
    Some(a.v + (b.v - a.v) * b.ease.at(u.clamp(0.0, 1.0)))
}

/// [`value`] as an ffmpeg expression of `var`. The moments are halved again and again, so that
/// thousands of points are looked through in a few steps.
pub fn expr(points: &[Pt], var: &str) -> String {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return "0".into();
    };
    if points.iter().all(|p| p.v == first.v) {
        return format!("{:.4}", first.v);
    }
    format!(
        "if(lt({var},{:.4}),{:.4},if(gte({var},{:.4}),{:.4},{}))",
        first.at,
        first.v,
        last.at,
        last.v,
        between(points, var)
    )
}

fn between(points: &[Pt], var: &str) -> String {
    match points {
        [a, b] => {
            if a.v == b.v || b.ease == Ease::Cut {
                return format!("{:.4}", a.v);
            }
            let u = format!("(({var}-{:.4})/{:.4})", a.at, (b.at - a.at).max(0.001));
            format!("({:.4}+({:.4})*{})", a.v, b.v - a.v, b.ease.of(&u))
        }
        _ => {
            let mid = points.len() / 2;
            format!(
                "if(lt({var},{:.4}),{},{})",
                points[mid].at,
                between(&points[..=mid], var),
                between(&points[mid..], var)
            )
        }
    }
}

/// The points that matter between `a` and `b`, counted from `a`: one more at each end.
pub fn within(points: &[Pt], a: f64, b: f64) -> Vec<Pt> {
    let from = points.partition_point(|p| p.at <= a).saturating_sub(1);
    let to = (points.partition_point(|p| p.at < b) + 1).min(points.len());
    let moved = points[from.min(to)..to].iter();
    moved.map(|p| Pt { at: p.at - a, ..*p }).collect()
}

/// Each value's points, by its name, in order.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Points(BTreeMap<String, Vec<Pt>>);

/// As it was written before a point had one value: where a picture is, and how opaque.
#[derive(Deserialize)]
struct Old {
    at: f64,
    x: f64,
    y: f64,
    #[serde(default = "super::one")]
    opacity: f64,
}

impl<'de> Deserialize<'de> for Points {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Either {
            Old(Vec<Old>),
            New(BTreeMap<String, Vec<Pt>>),
        }
        let mut all = match Either::deserialize(d)? {
            Either::New(all) => all,
            Either::Old(list) if list.is_empty() => BTreeMap::new(),
            Either::Old(list) => {
                let of = |f: fn(&Old) -> f64| list.iter().map(|k| pt(k.at, f(k))).collect();
                BTreeMap::from([
                    ("x".to_owned(), of(|k| k.x)),
                    ("y".to_owned(), of(|k| k.y)),
                    ("opacity".to_owned(), of(|k| k.opacity)),
                ])
            }
        };
        all.retain(|_, p| !p.is_empty());
        for p in all.values_mut() {
            p.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        Ok(Self(all))
    }
}

impl Points {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn of(&self, name: &str) -> &[Pt] {
        self.0.get(name).map_or(&[], Vec::as_slice)
    }

    /// Gives a value its points; none: it stands still again.
    pub fn set(&mut self, name: &str, mut points: Vec<Pt>) {
        points.sort_by(|a, b| a.at.total_cmp(&b.at));
        match points.is_empty() {
            true => self.0.remove(name),
            false => self.0.insert(name.to_owned(), points),
        };
    }

    /// Every moment as `to` has it, of the values `of` names (all without).
    pub fn moved(&mut self, of: &[&str], to: impl Fn(f64) -> f64) {
        for (name, points) in &mut self.0 {
            if of.is_empty() || of.contains(&name.as_str()) {
                points.iter_mut().for_each(|p| p.at = to(p.at));
            }
        }
    }

    /// Whether `next` goes on where this has come to after `len` seconds.
    pub fn goes_on(&self, next: &Self, len: f64) -> bool {
        let same = |(p, q): (&Pt, &Pt)| {
            (p.at - len - q.at).abs() < 0.004 && (p.v, p.ease) == (q.v, q.ease)
        };
        self.0.keys().eq(next.0.keys())
            && (self.0.values().zip(next.0.values()))
                .all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(same))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same table the page's own test reads.
    #[test]
    fn a_value_goes_through_its_points_as_in_the_page() {
        #[derive(Deserialize)]
        struct Case {
            points: Vec<Pt>,
            at: Vec<[f64; 2]>,
        }
        let cases = include_str!("../../../../app/src/editor/seq/keys.cases.json");
        let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
        for c in cases {
            for [t, v] in c.at {
                let got = value(&c.points, t).unwrap();
                assert!((got - v).abs() < 1e-6, "{t}: {got}, {v}");
            }
        }
        assert_eq!(value(&[], 1.0), None);
    }

    #[test]
    fn an_expression_halves_its_way() {
        assert_eq!(expr(&[pt(1.0, 5.0), pt(2.0, 5.0)], "t"), "5.0000");
        assert_eq!(
            expr(&[pt(1.0, 10.0), pt(3.0, 30.0)], "t"),
            "if(lt(t,1.0000),10.0000,if(gte(t,3.0000),30.0000,(10.0000+(20.0000)*((t-1.0000)/2.0000))))"
        );
        let many: Vec<Pt> = (0..4096)
            .map(|i| pt(f64::from(i), f64::from(i % 7)))
            .collect();
        let deep = expr(&many, "t");
        let mut open = 0_i32;
        let depth = deep.chars().map(|c| {
            open += i32::from(c == '(') - i32::from(c == ')');
            open
        });
        assert!(depth.max().unwrap() < 20);
    }

    #[test]
    fn the_old_list_reads_as_points() {
        let old = r#"[{"at":2.0,"x":0.5,"y":0.1,"opacity":0.4},{"at":0.0,"x":0.0,"y":0.1}]"#;
        let p: Points = serde_json::from_str(old).unwrap();
        assert_eq!(p.of("x"), [pt(0.0, 0.0), pt(2.0, 0.5)]);
        assert_eq!(p.of("opacity"), [pt(0.0, 1.0), pt(2.0, 0.4)]);
        let new = serde_json::to_string(&p).unwrap();
        assert_eq!(
            new,
            r#"{"opacity":[[0.0,1.0],[2.0,0.4]],"x":[[0.0,0.0],[2.0,0.5]],"y":[[0.0,0.1],[2.0,0.1]]}"#
        );
        assert_eq!(serde_json::from_str::<Points>(&new).unwrap(), p);
        let eased: Pt = serde_json::from_str(r#"[1, 2, "smooth"]"#).unwrap();
        assert_eq!(eased.ease, Ease::Smooth);
        assert_eq!(
            serde_json::to_string(&eased).unwrap(),
            r#"[1.0,2.0,"smooth"]"#
        );
        assert!(serde_json::from_str::<Points>("[]").unwrap().is_empty());
    }

    #[test]
    fn a_stretch_of_points_counts_from_its_start() {
        let all = [pt(0.0, 1.0), pt(5.0, 2.0), pt(9.0, 3.0), pt(20.0, 4.0)];
        assert_eq!(within(&all, 6.0, 8.0), [pt(-1.0, 2.0), pt(3.0, 3.0)]);
        assert_eq!(within(&all, 30.0, 31.0), [pt(-10.0, 4.0)]);
    }
}
