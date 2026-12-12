//! The fonts kept in the aftercast folder (`<home>/fonts`): what each file calls itself,
//! which is the name libass finds it by.

use std::fs;
use std::path::Path;

/// The family a `.ttf` or `.otf` names itself (its `name` table, id 1).
pub fn family(data: &[u8]) -> Option<String> {
    let u16_at = |i: usize| Some(u16::from_be_bytes(data.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_be_bytes(data.get(i..i + 4)?.try_into().ok()?));
    let table = (0..usize::from(u16_at(4)?))
        .map(|i| 12 + i * 16)
        .find(|&r| data.get(r..r + 4) == Some(b"name"))?;
    let at = u32_at(table + 8)? as usize;
    let strings = at + usize::from(u16_at(at + 4)?);
    let mut found = None;
    for r in (0..usize::from(u16_at(at + 2)?)).map(|i| at + 6 + i * 12) {
        if u16_at(r + 6)? != 1 {
            continue;
        }
        let from = strings + usize::from(u16_at(r + 10)?);
        let text = data.get(from..from + usize::from(u16_at(r + 8)?))?;
        // Windows' names are two bytes a letter; the old Mac ones one.
        let name = if u16_at(r)? == 1 {
            String::from_utf8_lossy(text).into_owned()
        } else {
            let wide: Vec<u16> = text
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            String::from_utf16_lossy(&wide)
        };
        if u16_at(r)? == 3 {
            return Some(name);
        }
        found = Some(name);
    }
    found
}

/// The `.ttf` and `.otf` files in `dir`, each with its family.
pub fn faces(dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let lower = file.to_lowercase();
            if !(lower.ends_with(".ttf") || lower.ends_with(".otf")) {
                return None;
            }
            Some((file, family(&fs::read(e.path()).ok()?)?))
        })
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_font_says_its_family() {
        // A font of one table, `name`, holding one Windows record: "Ab".
        let mut f = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        f.extend(b"name");
        f.extend([0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 22]);
        f.extend([0, 0, 0, 1, 0, 18]);
        f.extend([0, 3, 0, 1, 4, 9, 0, 1, 0, 4, 0, 0]);
        f.extend([0, b'A', 0, b'b']);
        assert_eq!(super::family(&f).as_deref(), Some("Ab"));
        assert_eq!(super::family(b"wOF2"), None);
    }
}
