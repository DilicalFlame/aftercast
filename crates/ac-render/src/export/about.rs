//! What a file says about itself: its title, who made it, when, where, under which licence, and
//! what it was made with.

use super::*;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct About {
    pub title: String,
    pub maker: String,
    /// A day, `2027-01-02`.
    pub date: String,
    /// Only when the owner says so.
    pub place: String,
    pub licence: String,
    /// Who made the pictures and sounds in it.
    pub credits: String,
}

impl About {
    /// The credits, and the place: there is no field for it that every kind of file has.
    fn comment(&self) -> String {
        let place = match self.place.trim() {
            "" => String::new(),
            p => format!("Place: {p}"),
        };
        let all = [self.credits.trim(), &place];
        all.into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// As ffmpeg writes it into `file`, a kind of file.
    pub(crate) fn args(&self, file: &str) -> Vec<String> {
        if matches!(file, "gif" | "png") {
            return Vec::new();
        }
        let comment = self.comment();
        let all = [
            ("title", self.title.trim()),
            ("artist", self.maker.trim()),
            ("date", self.date.trim()),
            ("copyright", self.licence.trim()),
            ("comment", &comment),
        ];
        let said = all.into_iter().filter(|x| !x.1.is_empty());
        said.flat_map(|(key, value)| ["-metadata".to_owned(), format!("{key}={value}")])
            .collect()
    }

    /// The same as XMP, which is what pictures have.
    fn xmp(&self) -> Option<String> {
        let safe = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let alt = |tag: &str, s: &str| match s.trim() {
            "" => String::new(),
            s => format!(
                "<dc:{tag}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:{tag}>",
                safe(s)
            ),
        };
        let one = |tag: &str, s: &str| match s.trim() {
            "" => String::new(),
            s => format!("<{tag}>{}</{tag}>", safe(s)),
        };
        let maker = match self.maker.trim() {
            "" => String::new(),
            s => format!(
                "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>",
                safe(s)
            ),
        };
        let all = [
            alt("title", &self.title),
            maker,
            alt("rights", &self.licence),
            alt("description", &self.credits),
            one("xmp:CreateDate", &self.date),
            one("photoshop:City", &self.place),
        ]
        .concat();
        (!all.is_empty()).then(|| {
            format!(
                "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\">{all}</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"r\"?>"
            )
        })
    }
}

/// Puts it into a PNG, after its first chunk (8 bytes of signature, 25 of `IHDR`).
pub(super) fn into_png(file: &Path, about: &About) -> Result<()> {
    let Some(xmp) = about.xmp() else {
        return Ok(());
    };
    let err = |e: std::io::Error| format!("{}: {e}", file.display());
    let mut png = fs::read(file).map_err(err)?;
    if png.len() < 33 || &png[1..4] != b"PNG" {
        return Err(format!("{}: not a PNG", file.display()));
    }
    let mut chunk = b"iTXtXML:com.adobe.xmp\0\0\0\0\0".to_vec();
    chunk.extend(xmp.as_bytes());
    let mut crc = flate2::Crc::new();
    crc.update(&chunk);
    let mut all = ((chunk.len() - 4) as u32).to_be_bytes().to_vec();
    all.extend(&chunk);
    all.extend(crc.sum().to_be_bytes());
    png.splice(33..33, all);
    ac_core::write_atomic(file, png).map_err(|e| e.to_string())
}
