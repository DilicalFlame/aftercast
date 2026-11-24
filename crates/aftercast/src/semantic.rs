//! Semantic search: transcript passages as vectors (BGE-M3 through llama-server, see
//! python/embed.py), kept in the library next to the text index.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use ac_core::Home;
use ac_core::config::Config;
use ac_library::{Library, Passage};

use crate::error::{AppError, Result};

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

/// One vector per text, from the helper script (starts the model, so it takes a few seconds
/// even for one text).
pub fn embed(home: &Home, config: &Config, texts: &[String]) -> Result<Vec<Vec<f32>>> {
    if !home.llama_server().exists() {
        return Err(usage(
            "semantic search needs llama.cpp and the embedding model: run `aftercast setup`",
        ));
    }
    let helpers = ac_post::write_helpers(home).map_err(usage)?;
    let input = helpers.join("embed-in.json");
    let output = helpers.join("embed-out.json");
    std::fs::write(&input, serde_json::to_string(texts).unwrap_or_default())?;
    let mut child = Command::new(home.python(&config.paths.python))
        .arg(helpers.join("embed.py"))
        .arg("--llama")
        .arg(home.llama_dir())
        .arg("--models")
        .arg(home.models_dir())
        .arg("--in")
        .arg(&input)
        .arg("--out")
        .arg(&output)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| usage(format!("cannot run Python ({e}); run `aftercast setup`")))?;
    let show = texts.len() > 64;
    if let Some(out) = child.stdout.take() {
        for line in std::io::BufReader::new(out).lines().map_while(|l| l.ok()) {
            if let (true, Some(Ok(p))) =
                (show, line.strip_prefix("progress ").map(str::parse::<f64>))
            {
                eprint!("\r  embedding {:>3.0}%", p * 100.0);
                let _ = std::io::stderr().flush();
            }
        }
    }
    let status = child.wait()?;
    if show {
        eprintln!();
    }
    if !status.success() {
        return Err(usage(
            "the embedding helper failed (is the model installed? run `aftercast setup`)",
        ));
    }
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&output)?)
        .map_err(|e| usage(format!("embedding output: {e}")))?;
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);
    v["vectors"]
        .as_array()
        .ok_or_else(|| usage("embedding output has no vectors"))?
        .iter()
        .map(|row| {
            row.as_array()
                .map(|r| r.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect())
                .ok_or_else(|| usage("embedding output: bad vector"))
        })
        .collect()
}

/// `aftercast library embed`: vectors for every session whose transcript has none (or
/// changed), or just `only`.
pub fn embed_sessions(
    home: &Home,
    config: &Config,
    lib: &mut Library,
    only: Option<PathBuf>,
    force: bool,
) -> Result<u8> {
    let dirs = match only {
        Some(d) => vec![d],
        None => ac_library::session_dirs(home, config),
    };
    let (mut done, mut passages, mut no_transcript) = (0, 0, 0);
    for dir in dirs {
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let chunks: Vec<Passage> = ac_library::passages(&dir);
        if chunks.is_empty() {
            no_transcript += 1;
            continue;
        }
        if !(force || lib.vectors_stale(&dir)) {
            continue;
        }
        println!("{name}: {} passages", chunks.len());
        let texts: Vec<String> = chunks
            .iter()
            .map(|c| c.text.chars().take(1200).collect())
            .collect();
        let vectors = embed(home, config, &texts)?;
        lib.store_vectors(&dir, &chunks, &vectors).map_err(usage)?;
        done += 1;
        passages += chunks.len();
    }
    if no_transcript > 0 {
        println!(
            "{no_transcript} sessions have no transcript yet: run `aftercast post <session>` first"
        );
    }
    if done == 0 && no_transcript == 0 {
        println!("nothing to do: every transcript has its vectors (--force redoes them)");
    } else if done > 0 {
        println!("embedded {passages} passages of {done} sessions");
    }
    Ok(ac_core::exit::OK)
}
