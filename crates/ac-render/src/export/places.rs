//! Where a video can go, a small file each (`places/*.toml`, and the owner's own in the home
//! folder): what it takes there, and the words to go with it.

use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// The preset its file is made by.
    pub preset: String,
    /// The longest it shows, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_s: Option<f64>,
    /// It is made for a phone held upright.
    #[serde(default)]
    pub upright: bool,
    /// The most letters of a title; none: it has no title of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<usize>,
    /// The most letters of the words under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<usize>,
    /// The most hashtags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<usize>,
    /// Where a file is handed in by hand.
    pub site: String,
    /// The app can put it there itself: the owner is signed in to YouTube.
    #[serde(default)]
    pub login: bool,
}

const OURS: [(&str, &str); 4] = [
    ("youtube", include_str!("../../places/youtube.toml")),
    ("shorts", include_str!("../../places/shorts.toml")),
    ("instagram", include_str!("../../places/instagram.toml")),
    ("tiktok", include_str!("../../places/tiktok.toml")),
];

/// The places there are: ours, then the owner's (`<home>/places/*.toml`).
pub fn places(home: &ac_core::Home) -> Vec<Place> {
    let read = |id: &str, text: &str| {
        let p: Place = toml::from_str(text).ok()?;
        // Only ours are signed in to.
        let login = p.login && OURS.iter().any(|o| o.0 == id);
        let id = id.to_owned();
        Some(Place { id, login, ..p })
    };
    let mut all: Vec<Place> = OURS.iter().filter_map(|(id, t)| read(id, t)).collect();
    for path in owned(home, "places") {
        let id = path.file_stem().unwrap_or_default().to_string_lossy();
        let text = fs::read_to_string(&path).unwrap_or_default();
        let Some(p) = read(&id, &text) else { continue };
        match all.iter_mut().find(|o| o.id == p.id) {
            Some(o) => *o = p,
            None => all.push(p),
        }
    }
    all
}

impl Place {
    /// What of a video `seconds` long and `frame` large does not fit there, in words.
    pub fn wrong(&self, item: &Item, seconds: f64, (w, h): (u32, u32)) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(max) = self.max_s.filter(|m| seconds > m + 0.5) {
            let most = match max {
                m if m >= 3600.0 => format!("{:.0} hours", m / 3600.0),
                m => format!("{:.0} minutes", m / 60.0),
            };
            out.push(format!("It is longer than {most}").replace("1 hours", "an hour"));
        }
        if self.upright && w > h {
            out.push("It is wide, and there it is watched upright".into());
        }
        if let Some(n) = self.title.filter(|n| item.title.chars().count() > *n) {
            out.push(format!("Its title has more than {n} letters"));
        }
        out
    }

    /// The words to put under it: the title first where there is no place for one, the
    /// description and its hashtags, as long as they may be.
    pub fn words(&self, item: &Item) -> String {
        let tags = item.tags.iter().take(self.tags.unwrap_or(usize::MAX));
        let tags: Vec<String> = tags
            .map(|t| format!("#{}", t.trim().replace([' ', '-'], "")))
            .collect();
        let title = self.title.is_none().then(|| item.title.trim());
        let text = item.description.as_deref().unwrap_or("").trim();
        let parts = [title.unwrap_or(""), text, &tags.join(" ")];
        let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        let all = parts.join("\n\n");
        match self.text {
            Some(n) if all.chars().count() > n => {
                let cut: String = all.chars().take(n - 3).collect();
                // Not in the middle of a word.
                let end = cut.rfind(char::is_whitespace).unwrap_or(cut.len());
                format!("{}...", cut[..end].trim_end())
            }
            _ => all,
        }
    }
}

#[test]
fn a_place_says_what_does_not_fit_and_cuts_its_words() {
    let home = ac_core::Home::new(std::env::temp_dir().join("ac-no-places"));
    let all = places(&home);
    assert_eq!(all.len(), OURS.len());
    let of = |id: &str| all.iter().find(|p| p.id == id).unwrap();
    let mut item: Item = serde_json::from_value(serde_json::json!({
        "id": "1", "kind": "short", "title": "By the sea", "slug": "a", "ranges": [],
        "description": "A day", "tags": ["slow travel", "sea"],
    }))
    .unwrap();
    let wide = (1920, 1080);
    assert_eq!(
        of("youtube").wrong(&item, 600.0, wide),
        Vec::<String>::new()
    );
    assert_eq!(of("instagram").wrong(&item, 600.0, wide).len(), 2);
    assert!(of("tiktok").wrong(&item, 170.0, (1080, 1920)).is_empty());
    assert_eq!(of("youtube").words(&item), "A day\n\n#slowtravel #sea");
    assert_eq!(
        of("tiktok").words(&item),
        "By the sea\n\nA day\n\n#slowtravel #sea"
    );
    item.description = Some("many words ".repeat(400));
    let cut = of("instagram").words(&item);
    assert!(cut.chars().count() <= 2200 && cut.ends_with("..."));
}
