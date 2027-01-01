//! Recording without a stream.

use super::*;

pub(super) fn rows() -> Vec<Setting> {
    vec![
        Setting {
            section: 9,
            group: "Recording",
            key: "record.retake_s",
            label: "Retake seconds",
            help: "x in a recording marks the last this many seconds as a bad take, cut by post.",
            kind: Kind::Int {
                min: 1,
                max: 120,
                step: 1,
            },
            when: When::Now,
            get: |c| Value::Int(c.record.retake_s.into()),
        },
        Setting {
            section: 9,
            group: "Recording",
            key: "record.countdown_s",
            label: "Countdown",
            help: "Seconds counted down before a recording starts; 0 starts at once.",
            kind: Kind::Int {
                min: 0,
                max: 10,
                step: 1,
            },
            when: When::Now,
            get: |c| Value::Int(c.record.countdown_s.into()),
        },
        Setting {
            section: 9,
            group: "Recording",
            key: "record.silent_mic_s",
            label: "Silent mic warning",
            help: "Seconds of silence from the mic while recording before the warning; 0 is off.",
            kind: Kind::Int {
                min: 0,
                max: 120,
                step: 5,
            },
            when: When::Now,
            get: |c| Value::Int(c.record.silent_mic_s.into()),
        },
    ]
}
