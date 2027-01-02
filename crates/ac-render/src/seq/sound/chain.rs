//! What a sound goes through before it is mixed, in one order: its two sides, its tone, how
//! even it is, what is done to it for effect, and where it is heard. The page plays the same (`app/src/editor/audio/`), with the same numbers.

use super::*;

/// One step of a chain. What a newer Aftercast put there is kept and passed over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub on: bool,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub values: serde_json::Map<String, serde_json::Value>,
}

/// The steps there are, in the order a sound goes through them; before all of them, the
/// [`Repairs`] of its file.
pub const STEPS: [&str; 9] = [
    "hum", "sides", "tone", "ess", "even", "crush", "chorus", "echo", "place",
];
/// What an echo has fallen to when no more of it is made.
const GONE: f64 = 0.01;
/// The voices of a chorus: milliseconds late, how loud, how often a second it goes back and
/// forth, and by how many milliseconds.
const CHOIR: [[f64; 4]; 3] = [
    [22.0, 0.5, 0.35, 2.0],
    [31.0, 0.42, 0.5, 2.4],
    [38.0, 0.35, 0.27, 1.8],
];
/// Hum: the tone of the mains and those above it that are heard.
const HUMS: u32 = 8;
/// Where the sharpness of an S begins, in hertz.
const SHARP: f64 = 5500.0;
/// The bands of the tone: a low cut, a low shelf, three bells, a high shelf.
pub const BANDS: [&str; 6] = ["cut", "low", "one", "two", "three", "high"];

/// Any sound as two sides, one of a single side as loud in both: a plain change of layout
/// would make that one 3 dB quieter.
pub const STEREO: &str = "aformat=channel_layouts=mono|stereo,pan=stereo|FL=FL+FC|FR=FR+FC";

/// A gain in dB as a factor.
pub fn factor(db: f64) -> f64 {
    10_f64.powf(db / 20.0)
}

/// How much of each side goes to each: left from left and right, right from left and right.
type Sides = [f64; 4];

impl Step {
    fn number(&self, key: &str) -> Option<f64> {
        self.values.get(key)?.as_f64().filter(|v| v.is_finite())
    }

    /// The numbers of a band: hertz, dB, and how narrow.
    fn band(&self, name: &str) -> Option<[f64; 3]> {
        let v = self.values.get(name)?.as_array()?;
        let at = |i: usize| v.get(i).and_then(serde_json::Value::as_f64);
        let gain = at(1).unwrap_or(0.0).clamp(-24.0, 24.0);
        let narrow = at(2).unwrap_or(1.0).clamp(0.1, 18.0);
        Some([at(0)?.clamp(20.0, 20_000.0), gain, narrow])
    }

    fn sides(&self) -> Sides {
        let [a, b, c, d]: Sides = match self.values.get("how").and_then(|v| v.as_str()) {
            Some("swap") => [0.0, 1.0, 1.0, 0.0],
            Some("left") => [1.0, 0.0, 1.0, 0.0],
            Some("right") => [0.0, 1.0, 0.0, 1.0],
            _ => [1.0, 0.0, 0.0, 1.0],
        };
        let w = self.number("width").unwrap_or(1.0).clamp(0.0, 2.0);
        let (same, other) = ((1.0 + w) / 2.0, (1.0 - w) / 2.0);
        [
            same * a + other * c,
            same * b + other * d,
            other * a + same * c,
            other * b + same * d,
        ]
    }

    /// The one slider of a step, 0 to 1.
    pub(super) fn amount(&self, plain: f64) -> f64 {
        self.number("amount").unwrap_or(plain).clamp(0.0, 1.0)
    }

    /// Which place, and how much of it.
    pub(super) fn place(&self) -> Option<(&str, f64)> {
        let name = self.values.get("in").and_then(|v| v.as_str())?;
        let on = self.on && self.name == "place" && places::names().any(|n| n == name);
        let plain = if places::beside(name) { 0.4 } else { 1.0 };
        Some((name, self.amount(plain))).filter(|p| on && p.1 > 0.0)
    }

    /// An echo's times, in seconds, and how loud each is.
    fn echoes(&self) -> Vec<(f64, f64)> {
        let time = self.number("time").unwrap_or(0.3).clamp(0.05, 2.0);
        let falls = 0.8 * self.amount(0.4);
        let all = (1..=24).map(|k| (time * f64::from(k), falls.powi(k)));
        all.take_while(|e| e.1 >= GONE).collect()
    }

    /// `n` keeps the names in the graph apart, `at` is the folder of the places.
    fn filters(&self, f: &mut String, n: &str, at: &Path) {
        match self.name.as_str() {
            "hum" => {
                let (hz, db) = (self.number("hz").unwrap_or(50.0), -40.0 * self.amount(0.8));
                for k in (1..=HUMS).filter(|_| db != 0.0) {
                    let hz = hz.clamp(40.0, 70.0) * f64::from(k);
                    // Three hertz to each side, however deep.
                    let q = hz / 6.0 / 10_f64.powf(db / 40.0);
                    let _ = write!(f, ",equalizer=f={hz:.2}:t=q:w={q:.2}:g={db:.2}:r=f64");
                }
            }
            "ess" => {
                let e = self.ess();
                let _ = write!(
                    f,
                    ",acrossover=split={SHARP}:order=4th[{n}low][{n}high];\n[{n}high]{}[{n}soft];\n[{n}low][{n}soft]amix=inputs=2:normalize=0",
                    compressor(e)
                );
            }
            "sides" => f.push_str(&matrix(self.sides())),
            "tone" => {
                for name in BANDS {
                    let Some([hz, db, q]) = self.band(name) else {
                        continue;
                    };
                    let _ = match name {
                        "cut" => write!(f, ",highpass=f={hz:.1}:t=q:w=0.70711"),
                        _ if db == 0.0 => Ok(()),
                        "low" => write!(f, ",lowshelf=f={hz:.1}:t=s:w=1:g={db:.2}"),
                        "high" => write!(f, ",highshelf=f={hz:.1}:t=s:w=1:g={db:.2}"),
                        _ => write!(f, ",equalizer=f={hz:.1}:t=q:w={q:.3}:g={db:.2}"),
                    };
                }
            }
            "even" => {
                let _ = write!(f, ",{}", compressor(self.even()));
            }
            "crush" => {
                let a = self.amount(0.5);
                let (bits, each) = (14.0 - 10.0 * a, 1.0 + (11.0 * a).round());
                // At one end of its `mix` are fewer bits, at the other fewer samples.
                let _ = write!(
                    f,
                    ",acrusher=bits={bits:.2}:mix=0:aa=0,acrusher=samples={each}:mix=1:aa=0"
                );
            }
            "chorus" => {
                let a = self.amount(0.5);
                let of = |k: usize, by: f64| CHOIR.map(|v| format!("{:.3}", v[k] * by)).join("|");
                let _ = write!(
                    f,
                    ",chorus=1:1:{}:{}:{}:{}",
                    of(0, 1.0),
                    of(1, a),
                    of(2, 1.0),
                    of(3, 1.0)
                );
            }
            "echo" => {
                let all = self.echoes();
                let of = |v: Vec<String>| v.join("|");
                if !all.is_empty() {
                    let times = all.iter().map(|e| format!("{:.1}", e.0 * 1000.0)).collect();
                    let falls = all.iter().map(|e| format!("{:.4}", e.1)).collect();
                    let _ = write!(f, ",aecho=1:1:{}:{}", of(times), of(falls));
                }
            }
            "place" => {
                let Some((name, a)) = self.place() else {
                    return;
                };
                let own = if places::beside(name) { 1.0 } else { 1.0 - a };
                let file = quoted(&at.join(format!("{name}.wav")));
                let _ = write!(
                    f,
                    ",asplit[{n}own][{n}in];\namovie={file}[{n}clap];\n[{n}in][{n}clap]afir=irnorm=-1,volume={a:.3}[{n}there];\n[{n}own]volume={own:.3}[{n}here];\n[{n}here][{n}there]amix=inputs=2:normalize=0"
                );
            }
            _ => {}
        }
    }

    /// What holds the sharpness of an S down.
    fn ess(&self) -> Even {
        let a = self.amount(0.5);
        Even {
            threshold: -24.0 - 20.0 * a,
            ratio: 1.0 + 7.0 * a,
            attack: 1.0,
            release: 60.0,
            makeup: 0.0,
        }
    }

    /// The five numbers of evenness: made from the one slider, or each as it was set.
    pub fn even(&self) -> Even {
        let a = self.number("amount").unwrap_or(0.5).clamp(0.0, 1.0);
        let (threshold, ratio) = (-20.0 - 28.0 * a, 1.0 + 4.0 * a);
        let of = |key: &str, plain: f64, low: f64, high: f64| {
            self.number(key).unwrap_or(plain).clamp(low, high)
        };
        Even {
            threshold: of("threshold", threshold, -60.0, 0.0),
            ratio: of("ratio", ratio, 1.0, 20.0),
            attack: of("attack", 5.0, 0.1, 500.0),
            release: of("release", 120.0, 10.0, 3000.0),
            // What speech at its usual level lost, for the most part.
            makeup: of("makeup", 25.0 * a * (1.0 - 1.0 / ratio), 0.0, 30.0),
        }
    }
}

/// dB, how many to one, milliseconds twice, dB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Even {
    pub threshold: f64,
    pub ratio: f64,
    pub attack: f64,
    pub release: f64,
    pub makeup: f64,
}

fn compressor(e: Even) -> String {
    format!(
        "acompressor=threshold={:.6}:ratio={:.3}:attack={:.2}:release={:.2}:makeup={:.4}",
        factor(e.threshold),
        e.ratio,
        e.attack,
        e.release,
        factor(e.makeup),
    )
}

fn matrix([ll, lr, rl, rr]: Sides) -> String {
    if [ll, lr, rl, rr] == [1.0, 0.0, 0.0, 1.0] {
        return String::new();
    }
    format!(",pan=stereo|c0={ll:.4}*c0+{lr:.4}*c1|c1={rl:.4}*c0+{rr:.4}*c1")
}

/// A place between the speakers: the side it goes away from gets quieter.
pub(super) fn placed(pan: f64) -> String {
    let p = pan.clamp(-1.0, 1.0);
    match p.abs() > 0.001 {
        true => matrix([1.0 - p.max(0.0), 0.0, 0.0, 1.0 + p.min(0.0)]),
        false => String::new(),
    }
}

/// The steps of a chain that are on, as ffmpeg has them, each led by a comma.
/// `n` keeps the names in the graph apart, `at` is the folder of the places.
pub(super) fn filters(chain: &[Step], n: &str, at: &Path) -> String {
    let mut f = String::new();
    for name in STEPS {
        for step in chain.iter().filter(|s| s.on && s.name == name) {
            step.filters(&mut f, n, at);
        }
    }
    f
}

/// How long a chain goes on sounding after the sound has ended, in seconds.
pub(super) fn tail(chain: &[Step]) -> f64 {
    let of = |s: &Step| match s.name.as_str() {
        "echo" => s.echoes().last().map_or(0.0, |e| e.0),
        "place" => s.place().map_or(0.0, |p| places::rings(p.0)),
        _ => 0.0,
    };
    chain.iter().filter(|s| s.on).map(of).sum()
}

/// A tone in words: `cut=80 low=200:-3 two=3000:2:1.5`.
pub fn tone(words: &str) -> Result<Step> {
    let mut values = serde_json::Map::new();
    for w in words.split_whitespace() {
        let (band, at) = w
            .split_once('=')
            .ok_or_else(|| format!("{w}: band=hertz:dB:narrow"))?;
        if !BANDS.contains(&band) {
            return Err(format!("{band}: the bands are {}", BANDS.join(", ")));
        }
        let n: std::result::Result<Vec<f64>, _> = at.split(':').map(str::parse).collect();
        let n = n.map_err(|_| format!("{w}: band=hertz:dB:narrow"))?;
        values.insert(band.into(), serde_json::json!(n));
    }
    Ok(step("tone", values))
}

pub fn step(name: &str, values: serde_json::Map<String, serde_json::Value>) -> Step {
    Step {
        name: name.into(),
        on: true,
        values,
    }
}

/// What the page's own test holds its sounds against, written by the same rules here.
#[test]
fn a_chain_is_written_as_the_page_plays_it() {
    #[derive(Deserialize)]
    struct Case {
        chain: Vec<Step>,
        filter: String,
    }
    let cases = include_str!("../../../../../app/src/editor/audio/cases.json");
    let cases: Vec<Case> = serde_json::from_str(cases).unwrap();
    for c in cases {
        assert_eq!(filters(&c.chain, "x", Path::new("places")), c.filter);
    }
    let t = tone("cut=80 two=3000:2:1.5").unwrap();
    assert_eq!(
        filters(&[t], "x", Path::new("")),
        ",highpass=f=80.0:t=q:w=0.70711,equalizer=f=3000.0:t=q:w=1.500:g=2.00"
    );
    assert!(tone("middle=3").is_err() && tone("cut").is_err());
    assert_eq!(placed(0.0), "");
}
