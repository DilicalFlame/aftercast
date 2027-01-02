//! What is heard that is not speech: laughter, applause, music, a door, rain
//! (python/sounds.py), on this computer.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Ctx, Result, models};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    /// Its name: `laughter`, `applause`, `music` and so on.
    pub kind: String,
    pub start: f64,
    pub end: f64,
    /// How sure that is, 0 to 1.
    pub p: f64,
}

/// The sounds of the recording, `speech` being where somebody speaks.
pub fn hear(ctx: &mut Ctx, speech: &[[f64; 2]]) -> Result<Vec<Sound>> {
    #[derive(Deserialize)]
    struct Answer {
        sounds: Vec<Sound>,
    }
    let model = ctx.home.models_dir().join("sounds/yamnet.onnx");
    // As it was recorded: of the voice alone they are taken out.
    let audio = ctx.media("audio16k.wav");
    let args = [
        "--model".into(),
        model.into(),
        "--audio".into(),
        audio.into(),
    ];
    let which = ("sounds", "listening", "sounds.py");
    Ok(models::ask::<Answer, 4>(ctx, which, args, &json!({ "speech": speech }))?.sounds)
}
