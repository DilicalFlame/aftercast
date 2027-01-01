//! Captions.

use super::*;

pub(super) fn rows() -> Vec<Setting> {
    use Kind::*;
    use When::*;
    let mut rows = vec![
        row(
            0,
            "Captions",
            "captions.enabled",
            "Live captions",
            "Caption your microphone on the captions overlay.",
            Bool,
            Now,
            |c| Value::Bool(c.captions.enabled),
        ),
        row(
            0,
            "Captions",
            "captions.device",
            "Microphone",
            "Name as ffmpeg lists it: ffmpeg -list_devices true -f dshow -i dummy.",
            Text,
            Now,
            |c| text(&c.captions.device),
        ),
        row(
            0,
            "Captions",
            "captions.model",
            "Captions model",
            "Smaller is faster: base.en and small.en keep up best; .en models are English only.",
            Choice(&[
                "tiny.en",
                "base.en",
                "small.en",
                "small",
                "medium",
                "distil-large-v3",
                "large-v3-turbo",
            ]),
            Now,
            |c| text(&c.captions.model),
        ),
        row(
            0,
            "Sync",
            "stream.delay_ms",
            "Stream delay (ms)",
            "OBS shows cameras, captures and audio this late so captions land on the words; overlays and scene switches wait too. 0 is off.",
            Int {
                min: 0,
                max: 500,
                step: 50,
            },
            Now,
            |c| Value::Int(c.stream.delay_ms.into()),
        ),
    ];
    rows.extend(frame!(0, "Captions", captions));
    rows
}
