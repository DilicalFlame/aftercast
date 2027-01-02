//! What lies over a video that is sent for notes: the time as the editor counts it, the name and
//! the version, and a mark across it where the owner wrote one.

use super::*;

/// Writes `notes.ass` into `dir` for a picture `w` by `h`, and gives the filters that draw it
/// and the time, in the order they are used.
pub(crate) fn over(
    dir: &Path,
    plan: &Plan,
    title: &str,
    (w, h): (u32, u32),
    fps: f64,
) -> Result<Vec<String>> {
    let size = (f64::from(w.min(h)) * 0.036).round().max(9.0);
    let pad = (size * 0.9).round();
    let plain = |s: &str| s.replace(['{', '}', '\\'], "").replace(['\r', '\n'], " ");
    let name = match plan.ask.version {
        Some(n) => format!("{}, version {n}", plain(title)),
        None => plain(title),
    };
    let mut lines = format!("Dialogue: 0,0:00:00.00,9:59:59.00,Name,,0,0,0,,{name}\n");
    let mark = plain(plan.ask.mark.trim());
    if !mark.is_empty() {
        // As large as goes across.
        let large =
            (f64::from(w) * 1.3 / mark.chars().count().max(6) as f64).min(f64::from(h) / 4.0);
        lines +=
            &format!("Dialogue: 0,0:00:00.00,9:59:59.00,Mark,,0,0,0,,{{\\fs{large:.0}}}{mark}\n");
    }
    let style = |name: &str, colour: &str, back: &str, angle: u32, border: u32, place: u32| {
        format!(
            "Style: {name},Arial,{size},{colour},{colour},{back},{back},-1,0,0,0,100,100,0,\
             {angle},{border},{},0,{place},{pad},{pad},{pad},1\n",
            if border == 3 {
                (size * 0.25).round()
            } else {
                0.0
            }
        )
    };
    let ass = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, \
         Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, \
         Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n{}{}\n[Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{lines}",
        style("Name", "&H00FFFFFF", "&H60000000", 0, 3, 7),
        style("Mark", "&HA0FFFFFF", "&HFF000000", 20, 1, 5),
    );
    write(&dir.join("notes.ass"), &ass)?;
    let from = ac_core::time::timecode(plan.ask.from.unwrap_or(0.0), fps);
    Ok(vec![time(&from, fps, size, pad)])
}

/// The time, counted by ffmpeg from `from` on.
fn time(from: &str, fps: f64, size: f64, pad: f64) -> String {
    // The same font on every Windows; elsewhere the one ffmpeg finds.
    let font = ["C:/Windows/Fonts/arialbd.ttf", "C:/Windows/Fonts/arial.ttf"];
    let font = font.iter().find(|f| Path::new(f).is_file());
    let font = font.map_or(String::new(), |f| {
        format!("fontfile='{}':", f.replace(':', "\\:"))
    });
    let whole = fps.round().max(1.0);
    let rate = match fps < whole - 0.005 {
        true => format!("{:.0}/1001", whole * 1000.0),
        false => format!("{whole:.0}"),
    };
    format!(
        "drawtext={font}timecode='{}':rate={rate}:fontsize={size}:fontcolor=white:box=1:\
         boxcolor=black@0.62:boxborderw={}:x=w-tw-{pad}:y={pad}",
        from.replace(':', "\\:"),
        (size * 0.25).round()
    )
}

#[test]
fn the_time_begins_where_the_part_does() {
    let of = |secs, fps| time(&ac_core::time::timecode(secs, fps), fps, 20.0, 8.0);
    assert!(of(62.5, 30.0).contains(r"timecode='00\:01\:02\:15':rate=30:"));
    // Two names are left out each minute, as the editor leaves them out.
    let ntsc = of(60.06, 30000.0 / 1001.0);
    assert!(
        ntsc.contains(r"timecode='00\:01\:00;02':rate=30000/1001:"),
        "{ntsc}"
    );
}
