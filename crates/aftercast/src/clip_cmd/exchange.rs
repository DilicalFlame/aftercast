//! The timeline handed to another editor, and one of theirs taken in.

use std::path::Path;

use ac_core::Home;
use ac_post::Ctx;
use ac_render::exchange::{self, Out, To};
use ac_render::{edit, seq};

use super::Words;
use crate::board_cmd;

/// Writes the folder for another editor.
pub fn write(home: &Home, ctx: &mut Ctx, to: To) -> Words<Out> {
    let seq = seq::load(&ctx.place)?;
    let found = board_cmd::media(home, &ctx.dir, &seq);
    exchange::write(ctx, &found, to)
}

/// Takes in an OpenTimelineIO file; what could not be read, in words.
pub fn read(ctx: &mut Ctx, file: &Path) -> Words<Vec<String>> {
    let back = exchange::read(ctx, file)?;
    if let Some(cuts) = &back.cuts {
        edit::save(&ctx.place, cuts)?;
    }
    seq::save(&ctx.place, &back.seq)?;
    Ok(back.lost)
}
