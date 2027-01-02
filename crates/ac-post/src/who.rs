//! Who speaks when (python/who.py): the words of a recording divided by voice, and what a voice
//! is like. All of it on this computer; nothing of a voice is kept here.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Ctx, Result, models};

/// People told apart at most when nobody says how many there are.
const MOST: usize = 8;

/// A voice as numbers, of length 1: two are as alike as their product.
pub type Voice = Vec<f64>;

#[derive(Debug, Deserialize)]
pub struct Heard {
    /// What each person's voice is like, as they first speak.
    pub voices: Vec<Voice>,
    /// For each word of each line whose it is, from 1; 0: nobody's.
    pub words: Vec<Vec<u32>>,
}

/// Whose each word of `lines` is, given as where it is. `people`: how many there are, or 0 to
/// find out.
pub fn hear(ctx: &mut Ctx, lines: &[Vec<[f64; 2]>], people: usize) -> Result<Heard> {
    ask(
        ctx,
        &json!({ "lines": lines, "people": people, "most": MOST }),
    )
}

/// What the voice of these stretches, all of one person, is like.
pub fn voice(ctx: &mut Ctx, parts: &[[f64; 2]]) -> Result<Voice> {
    #[derive(Deserialize)]
    struct One {
        voice: Voice,
    }
    Ok(ask::<One>(ctx, &json!({ "voice": parts }))?.voice)
}

/// How alike two voices are: 1 the same, and about 0 for two people.
pub fn alike(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn ask<T: DeserializeOwned>(ctx: &mut Ctx, tasks: &Value) -> Result<T> {
    let (folder, audio) = (ctx.home.models_dir().join("who"), ctx.speech());
    let args = [
        "--models".into(),
        folder.into(),
        "--audio".into(),
        audio.into(),
    ];
    models::ask(ctx, ("who", "voices", "who.py"), args, tasks)
}
