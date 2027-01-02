//! `aftercast models`: what is on this computer, fetched and taken away.

use ac_core::{Home, exit};
use ac_post::models;

use crate::cli::ModelsAction;
use crate::error::{AppError, Result};

pub fn run(home: &Home, action: Option<ModelsAction>) -> Result<u8> {
    let of = |id: &str| models::named(id).map_err(AppError::Usage);
    match action.unwrap_or(ModelsAction::List) {
        ModelsAction::List => {
            for m in models::all() {
                let here = match m.path(home) {
                    Some(_) => "here",
                    None => "",
                };
                let size = size(m.size());
                println!("{:<14} {here:<5} {size:>8}  {} ({})", m.id, m.does, m.name);
            }
        }
        ModelsAction::Get { id } => {
            let m = of(&id)?;
            let mut last = 0;
            m.get(home, None, |f| {
                let tenth = (f * 10.0) as u32;
                if tenth > last {
                    last = tenth;
                    println!("{}%", tenth * 10);
                }
            })
            .map_err(AppError::Usage)?;
            println!("{} is here", m.name);
        }
        ModelsAction::Remove { id } => {
            let m = of(&id)?;
            m.remove(home).map_err(AppError::Usage)?;
            println!("{} is gone, {} free again", m.name, size(m.size()));
        }
    }
    Ok(exit::OK)
}

fn size(bytes: u64) -> String {
    match bytes as f64 / 1e6 {
        mb if mb >= 1000.0 => format!("{:.1} GB", mb / 1000.0),
        mb => format!("{mb:.0} MB"),
    }
}
