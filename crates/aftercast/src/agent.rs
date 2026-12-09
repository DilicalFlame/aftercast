//! The assistant on a model Groq hosts, for when there is no Claude Code: the same
//! instructions, and four tools in place of Claude Code's (run an aftercast command, read a
//! file, search a file, write under `ai/`). The model asks for a tool, gets its answer, and
//! so on until it reports.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

const URL: &str = "https://api.groq.com/openai/v1/chat/completions";
/// Most characters of one tool's answer that the model is given, and of the whole talk
/// (beyond it the oldest tool answers are dropped). Both shrink to what a key may send in
/// a minute, which Groq's free allowance makes small: see `fit`.
const MOST: usize = 12_000;
const ROOM: usize = 150_000;
/// Most times the model is asked in one turn.
const ROUNDS: usize = 80;
/// The aftercast commands the model may run: those the skills use.
const COMMANDS: [&str; 4] = ["edit", "video", "render", "chapter"];

/// What the model is told about its tools, after the skills.
pub const NOTE: &str = "## Your tools\n\n\
    You are not Claude Code. You have four tools: `aftercast` runs one aftercast command \
    (edit, video, chapter, or render with --dry-run; one command a call, no shell, pipes or \
    redirection), `read` reads a text file of the project, `search` finds lines of a file \
    that hold a text, and `write` writes a file under `ai/`. Large files come in parts: ask \
    for the next part with `from`. You cannot see pictures: do not read frames, and where \
    the instructions say to look at a frame, say in your report that you could not. Work in \
    small steps, read a command's answer before the next one, and never guess a line \
    number or a time: read it first.";

fn tools() -> Value {
    let tool = |name: &str, about: &str, props: Value, need: &[&str]| {
        json!({ "type": "function", "function": { "name": name, "description": about,
            "parameters": { "type": "object", "properties": props, "required": need } } })
    };
    let text = |about: &str| json!({ "type": "string", "description": about });
    json!([
        tool(
            "aftercast",
            "Run one aftercast command in the project folder and get what it prints.",
            json!({ "command": text("The command line, e.g. `aftercast edit list --session NAME`") }),
            &["command"]
        ),
        tool(
            "read",
            "Read a text file of the project.",
            json!({ "path": text("Path within the project folder, e.g. derived/chunks.json"),
                "from": { "type": "integer", "description": "First line to give, from 1" } }),
            &["path"]
        ),
        tool(
            "search",
            "The lines of a file that contain a text (letter case ignored), with line numbers.",
            json!({ "path": text("Path within the project folder"), "text": text("What to look for") }),
            &["path", "text"]
        ),
        tool(
            "write",
            "Write a file under ai/ in the project folder, replacing it.",
            json!({ "path": text("e.g. ai/suggestions.json"), "content": text("The whole file") }),
            &["path", "content"]
        ),
    ])
}

/// A command line in words: quotes hold a word together.
fn words(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quote, mut open) = (Vec::new(), String::new(), None, false);
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => (quote, open) = (Some(c), true),
            None if c.is_whitespace() => {
                if open || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            None => word.push(c),
        }
    }
    if open || !word.is_empty() {
        out.push(word);
    }
    out
}

/// The arguments of an aftercast command the model may run, or why it may not.
fn command(line: &str) -> Result<Vec<String>, String> {
    let mut args = words(line);
    if args.first().is_some_and(|a| a == "aftercast") {
        args.remove(0);
    }
    let first = args.first().map(String::as_str).unwrap_or("");
    if !COMMANDS.contains(&first) {
        return Err(format!(
            "not allowed: only aftercast {} can be run here",
            COMMANDS.join(", ")
        ));
    }
    if first == "render" && !args.iter().any(|a| a == "--dry-run") {
        return Err("not allowed: render only with --dry-run; the owner exports".into());
    }
    if args
        .iter()
        .any(|a| matches!(a.as_str(), "|" | ">" | "&&" | ";"))
    {
        return Err("one command a call: no pipes or redirection".into());
    }
    Ok(args)
}

/// `path` within `dir`, refused when it leads out of it.
fn within(dir: &Path, path: &str) -> Result<PathBuf, String> {
    let rel = Path::new(path);
    let inside = rel.components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    });
    if !inside || path.is_empty() {
        return Err(format!("{path}: give a path within the project folder"));
    }
    Ok(dir.join(rel))
}

fn cap(mut text: String, most: usize) -> String {
    if text.len() > most {
        let mut end = most;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n(cut short here)");
    }
    text
}

fn read(dir: &Path, path: &str, from: usize, most: usize) -> Result<String, String> {
    let file = within(dir, path)?;
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    if matches!(ext, "jpg" | "jpeg" | "png" | "mp4" | "mov" | "wav" | "mkv") {
        return Err(format!("{path}: not text, and you cannot see pictures"));
    }
    let text = fs::read_to_string(&file).map_err(|e| format!("{path}: {e}"))?;
    let total = text.lines().count();
    let (mut out, mut last) = (String::new(), from.max(1) - 1);
    for line in text.lines().skip(from.max(1) - 1) {
        if !out.is_empty() && out.len() + line.len() > most {
            break;
        }
        out.push_str(line);
        out.push('\n');
        last += 1;
    }
    // One line longer than the room there is.
    let mut out = cap(out, most);
    if last < total {
        out.push_str(&format!(
            "(lines {} to {last} of {total}: read on with from = {})",
            from.max(1),
            last + 1
        ));
    }
    Ok(out)
}

fn search(dir: &Path, path: &str, text: &str, most: usize) -> Result<String, String> {
    let file = fs::read_to_string(within(dir, path)?).map_err(|e| format!("{path}: {e}"))?;
    let want = text.to_lowercase();
    let found: Vec<String> = file
        .lines()
        .enumerate()
        .filter(|(_, l)| l.to_lowercase().contains(&want))
        .take(80)
        .map(|(i, l)| format!("{}: {}", i + 1, l.chars().take(300).collect::<String>()))
        .collect();
    Ok(if found.is_empty() {
        "no line has it".into()
    } else {
        cap(found.join("\n"), most)
    })
}

fn write(dir: &Path, path: &str, content: &str) -> Result<String, String> {
    let file = within(dir, path)?;
    if !Path::new(path).starts_with("ai") {
        return Err("only files under ai/ can be written".into());
    }
    if path.ends_with(".json") {
        serde_json::from_str::<Value>(content)
            .map_err(|e| format!("not written: bad JSON: {e}"))?;
    }
    fs::create_dir_all(file.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
    fs::write(&file, content).map_err(|e| format!("{path}: {e}"))?;
    Ok(format!("written: {path}"))
}

/// What a tool the model asked for answers, and the step the page shows for it. `run` runs
/// an aftercast command and gives what it printed.
fn tool(
    dir: &Path,
    name: &str,
    args: &Value,
    most: usize,
    run: &mut impl FnMut(&[String]) -> String,
) -> (String, String) {
    let s = |k: &str| args[k].as_str().unwrap_or("");
    let (step, answer) = match name {
        "aftercast" => (
            s("command").to_owned(),
            command(s("command")).map(|a| cap(run(&a), most)),
        ),
        "read" => (
            format!("read {}", s("path")),
            read(
                dir,
                s("path"),
                args["from"].as_u64().unwrap_or(1) as usize,
                most,
            ),
        ),
        "search" => (
            format!("search {}: {}", s("path"), s("text")),
            search(dir, s("path"), s("text"), most),
        ),
        "write" => (
            format!("write {}", s("path")),
            write(dir, s("path"), s("content")),
        ),
        _ => (name.to_owned(), Err(format!("no tool is called {name}"))),
    };
    let answer = answer.unwrap_or_else(|e| e);
    (
        step,
        if answer.trim().is_empty() {
            "done (it printed nothing)".into()
        } else {
            answer
        },
    )
}

/// One question to Groq. A key that has used up its minute gives way to the next; when all
/// have, it waits as long as Groq says. `Ok(Err(text))` is a tool call the model got wrong,
/// or (text empty) a question larger than the key's allowance. `limit` is that allowance,
/// in tokens a minute, once Groq has told it.
fn send(
    client: &reqwest::blocking::Client,
    keys: &[String],
    at: &mut usize,
    body: &Value,
    limit: &mut usize,
    stopping: &impl Fn() -> bool,
) -> Result<Result<Value, String>, String> {
    let mut busy = 0;
    loop {
        if stopping() {
            return Err(ac_post::tool::STOPPED.into());
        }
        let res = client
            .post(URL)
            .bearer_auth(&keys[*at % keys.len()])
            .json(body)
            .send()
            .map_err(|e| format!("Groq: {e}"))?;
        let status = res.status().as_u16();
        let wait = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok()?.parse::<f64>().ok())
            .unwrap_or(5.0);
        let told = res
            .headers()
            .get("x-ratelimit-limit-tokens")
            .and_then(|v| v.to_str().ok()?.parse::<usize>().ok());
        let v: Value = res.json().map_err(|e| format!("Groq: {e}"))?;
        let said = v["error"]["message"].as_str().unwrap_or("");
        // A refusal for size names the allowance in its words: "... Limit 8000, Requested ...".
        let told = told.or_else(|| {
            let digits = said.split("Limit ").nth(1)?;
            digits[..digits.find(|c: char| !c.is_ascii_digit())?]
                .parse()
                .ok()
        });
        if let Some(told) = told {
            *limit = told;
        }
        match status {
            200 => return Ok(Ok(v)),
            429 => {
                *at += 1;
                busy += 1;
                if busy > keys.len() * 6 {
                    return Err(format!("Groq is over its limit on every key: {said}"));
                }
                if busy % keys.len() == 0 {
                    // Every key is waiting.
                    for _ in 0..(wait.clamp(1.0, 60.0).ceil() as u32) {
                        if stopping() {
                            return Err(ac_post::tool::STOPPED.into());
                        }
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
            413 if told.is_some() => return Ok(Err(String::new())),
            413 => return Err(format!("Groq refused the question as too large: {said}")),
            400 if v["error"]["code"] == "tool_use_failed" => {
                return Ok(Err(v["error"]["failed_generation"]
                    .as_str()
                    .unwrap_or(said)
                    .chars()
                    .take(600)
                    .collect()));
            }
            _ => return Err(format!("Groq ({status}): {said}")),
        }
    }
}

/// Makes `talk` fit in `room` characters: the oldest answers of tools are dropped, and then
/// the latest is cut short. False when it still does not fit.
fn fit(talk: &mut [Value], room: usize) -> bool {
    let size = |t: &[Value]| t.iter().map(|m| m.to_string().len()).sum::<usize>();
    let answers: Vec<usize> = (0..talk.len())
        .filter(|&i| talk[i]["role"] == "tool")
        .collect();
    let Some((&last, older)) = answers.split_last() else {
        return size(talk) <= room;
    };
    for &i in older {
        if size(talk) <= room {
            return true;
        }
        talk[i]["content"] = json!("(dropped to save room: ask again if it is needed)");
    }
    let over = size(talk).saturating_sub(room);
    if over > 0 {
        let text = talk[last]["content"].as_str().unwrap_or("").to_owned();
        talk[last]["content"] = json!(cap(text.clone(), text.len().saturating_sub(over + 40)));
    }
    size(talk) <= room
}

/// The model's words without what it thought aloud.
fn spoken(text: &str) -> String {
    let mut out = text.to_owned();
    while let (Some(a), Some(b)) = (out.find("<think>"), out.find("</think>")) {
        if b < a {
            break;
        }
        out.replace_range(a..b + "</think>".len(), "");
    }
    out.trim().to_owned()
}

/// One turn: asks `model` until it answers without asking for a tool, and gives that
/// answer. `past` is what was asked and answered before, `step(kind, text)` gets what it
/// says (`say`) and does (`run`) on the way.
#[allow(clippy::too_many_arguments)]
pub fn turn(
    keys: &[String],
    model: &str,
    system: &str,
    past: &[(String, String)],
    prompt: &str,
    dir: &Path,
    mut run: impl FnMut(&[String]) -> String,
    mut step: impl FnMut(&str, &str),
    stopping: impl Fn() -> bool,
) -> Result<String, String> {
    if keys.is_empty() {
        return Err("there is no Groq key: add one in Prepare".into());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;
    let mut talk = vec![json!({ "role": "system", "content": system })];
    for (asked, answered) in past {
        talk.push(json!({ "role": "user", "content": asked }));
        talk.push(json!({ "role": "assistant", "content": answered }));
    }
    talk.push(json!({ "role": "user", "content": prompt }));
    let (mut at, mut wrong, mut limit) = (0, 0, usize::MAX / 4);
    for _ in 0..ROUNDS {
        // A token is three characters or more; the tools' descriptions take some of the room.
        let room = ROOM.min((limit * 3).saturating_sub(2500));
        let most = MOST.min(room / 5).max(1200);
        let fits = fit(&mut talk, room);
        let body = json!({ "model": model, "messages": talk, "tools": tools(),
            "tool_choice": "auto", "temperature": 0.2 });
        let v = match send(&client, keys, &mut at, &body, &mut limit, &stopping)? {
            Ok(v) => v,
            Err(failed) if failed.is_empty() => {
                // Too large for a minute of this key. Asked again when there is less to send.
                if !fits || room >= ROOM.min((limit * 3).saturating_sub(2500)) {
                    return Err(format!(
                        "this is more than Groq lets a key send in a minute ({limit} tokens): \
                         it needs Groq's paid tier, or Claude"
                    ));
                }
                continue;
            }
            Err(failed) => {
                wrong += 1;
                if wrong > 3 {
                    return Err(format!("{model} could not form a tool call: {failed}"));
                }
                talk.push(json!({ "role": "user", "content": format!(
                    "That tool call could not be read:\n{failed}\nCall the tool again, its \
                     arguments as one valid JSON object." ) }));
                continue;
            }
        };
        let msg = &v["choices"][0]["message"];
        let text = spoken(msg["content"].as_str().unwrap_or(""));
        let calls = msg["tool_calls"].as_array().cloned().unwrap_or_default();
        if calls.is_empty() {
            if !text.is_empty() {
                return Ok(text);
            }
            // Thought and then stopped, as these models at times do: asked to go on.
            wrong += 1;
            if wrong > 3 {
                return Err(format!(
                    "{model} answered nothing ({})",
                    v["choices"][0]["finish_reason"]
                        .as_str()
                        .unwrap_or("no reason given")
                ));
            }
            talk.push(json!({ "role": "user", "content":
                "Go on: call the next tool, or give your report if the work is done." }));
            continue;
        }
        if !text.is_empty() {
            step("say", &text);
        }
        talk.push(json!({ "role": "assistant", "content": text, "tool_calls": calls }));
        for call in &calls {
            let f = &call["function"];
            let args: Value =
                serde_json::from_str(f["arguments"].as_str().unwrap_or("{}")).unwrap_or_default();
            let (did, answer) = tool(dir, f["name"].as_str().unwrap_or(""), &args, most, &mut run);
            step("run", &did);
            talk.push(json!({ "role": "tool", "tool_call_id": call["id"], "content": answer }));
            if stopping() {
                return Err(ac_post::tool::STOPPED.into());
            }
        }
    }
    Err(format!("{model} did not finish in {ROUNDS} steps"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_tools_stay_within_the_project_and_the_allowed_commands() {
        assert_eq!(
            command("aftercast chapter add --at 12 \"A new start\" --session x").unwrap(),
            [
                "chapter",
                "add",
                "--at",
                "12",
                "A new start",
                "--session",
                "x"
            ]
        );
        assert!(command("aftercast push --session x").is_err());
        assert!(command("aftercast render x").is_err());
        assert!(command("aftercast render x --dry-run").is_ok());
        assert!(command("aftercast edit list | head").is_err());

        let dir = std::env::temp_dir().join(format!("ac-agent-{}", std::process::id()));
        fs::create_dir_all(dir.join("derived")).unwrap();
        let lines: String = (1..=3000)
            .map(|i| format!("line {i} of the Test\n"))
            .collect();
        fs::write(dir.join("derived/a.txt"), lines).unwrap();
        let mut ran = Vec::new();
        let mut call = |name: &str, args: Value| {
            tool(&dir, name, &args, MOST, &mut |a: &[String]| {
                ran.push(a.join(" "));
                "ok".into()
            })
            .1
        };
        let part = call("read", json!({ "path": "derived/a.txt" }));
        assert!(part.starts_with("line 1 of") && part.len() <= MOST + 80);
        let next: usize = part
            .rsplit("from = ")
            .next()
            .unwrap()
            .trim_end_matches(')')
            .parse()
            .unwrap();
        assert!(
            call("read", json!({ "path": "derived/a.txt", "from": next }))
                .starts_with(&format!("line {next} "))
        );
        assert!(
            call(
                "search",
                json!({ "path": "derived/a.txt", "text": "2999 OF the test" })
            )
            .starts_with("2999: ")
        );
        assert!(call("read", json!({ "path": "../secret.txt" })).contains("within the project"));
        assert!(
            call("write", json!({ "path": "derived/a.txt", "content": "x" }))
                .contains("only files under ai/")
        );
        assert!(call("write", json!({ "path": "ai/s.json", "content": "{" })).contains("bad JSON"));
        assert_eq!(
            call("write", json!({ "path": "ai/s.json", "content": "{}" })),
            "written: ai/s.json"
        );
        assert_eq!(
            call("aftercast", json!({ "command": "aftercast edit list" })),
            "ok"
        );
        assert!(
            call("aftercast", json!({ "command": "aftercast rm x" })).starts_with("not allowed")
        );
        assert_eq!(ran, ["edit list"]);
        assert_eq!(spoken("<think>hm</think> Done."), "Done.");
        // A small allowance: old answers go, the latest is cut, the question stays.
        let mut talk = vec![
            json!({ "role": "user", "content": "q" }),
            json!({ "role": "tool", "content": "a".repeat(900) }),
            json!({ "role": "tool", "content": "b".repeat(900) }),
        ];
        assert!(fit(&mut talk, 600));
        assert!(talk[1]["content"].as_str().unwrap().starts_with("(dropped"));
        assert!(talk[2]["content"].as_str().unwrap().starts_with("bbb"));
        assert_eq!(talk[0]["content"], "q");
        fs::remove_dir_all(&dir).unwrap();
    }
}
