//! The actions of the apps with the keys in force, and changing one (`ac_core::action`).

use std::sync::Arc;

use ac_core::action::{self, Set};
use ac_core::config::{self, Config, Value as Saved};
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::{Api, App, refuse};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/actions", get(all))
        .route("/api/actions/key", post(key))
        .route("/api/actions/set", post(set))
}

/// The table, and which keys the owner changed.
async fn all(State(app): State<Arc<App>>) -> Api {
    let keys = Config::load(&app.config_path).map_err(refuse)?.keys;
    let own: Vec<&String> = keys.own.keys().collect();
    let all = action::in_force(&keys);
    Ok(Json(json!({ "set": keys.set, "own": own, "actions": all })))
}

#[derive(Deserialize)]
struct KeyReq {
    id: String,
    /// Its keys from now on; none at all puts back those of the set.
    keys: Option<Vec<String>>,
    /// Another action has the key: it gets the first one this action had.
    #[serde(default)]
    swap: bool,
}

/// The keys an action has in a set when nobody changed them.
fn usual_of(id: &str, set: Set) -> Vec<String> {
    let all = action::table();
    (all.iter().find(|a| a.id == id)).map_or_else(Vec::new, |a| action::usual(a, set))
}

async fn key(State(app): State<Arc<App>>, Json(req): Json<KeyReq>) -> Api {
    let had = Config::load(&app.config_path).map_err(refuse)?.keys;
    let now = action::in_force(&had);
    let one = now.iter().find(|a| a.id == req.id);
    let one = one.ok_or_else(|| refuse(format!("no action {}", req.id)))?;
    let usual = usual_of(&one.id, had.set);
    let keys = match req.keys {
        Some(keys) => keys
            .iter()
            .map(|k| action::tidy(k))
            .collect::<Result<Vec<_>, _>>()
            .map_err(refuse)?,
        None => usual.clone(),
    };
    let mut change: Vec<(String, Option<Saved>)> = Vec::new();
    // Only what differs from the set is written.
    let differs = (keys != usual).then(|| Saved::List(keys.clone()));
    change.push((format!("keys.{}", one.id), differs));
    for k in &keys {
        let Some(other) = action::taken(&now, one, k) else {
            continue;
        };
        if !req.swap {
            return Err(refuse(format!("{k} is already {:?}", other.words)));
        }
        let mut theirs: Vec<String> = other.keys.iter().filter(|x| *x != k).cloned().collect();
        theirs.extend(one.keys.first().filter(|x| !keys.contains(x)).cloned());
        let theirs = (theirs != usual_of(&other.id, had.set)).then_some(Saved::List(theirs));
        change.push((format!("keys.{}", other.id), theirs));
    }
    write(&app, change)?;
    all(State(app)).await
}

#[derive(Deserialize)]
struct SetReq {
    set: Set,
}

/// Another set of keys: what the owner changed by hand goes with the old one.
async fn set(State(app): State<Arc<App>>, Json(req): Json<SetReq>) -> Api {
    let had = Config::load(&app.config_path).map_err(refuse)?.keys;
    let mut change: Vec<(String, Option<Saved>)> = had
        .own
        .keys()
        .map(|id| (format!("keys.{id}"), None))
        .collect();
    let name = match req.set {
        Set::Before => "before",
        Set::Premiere => "premiere",
    };
    change.push(("keys.set".into(), Some(Saved::Text(name.into()))));
    write(&app, change)?;
    all(State(app)).await
}

fn write(
    app: &App,
    change: Vec<(String, Option<Saved>)>,
) -> Result<(), (axum::http::StatusCode, String)> {
    let change = change.iter().map(|(k, v)| (k.as_str(), v.clone()));
    config::set_values(&app.config_path, change).map_err(refuse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_taken_key_is_refused_or_swapped() {
        let dir = tempfile::tempdir().unwrap();
        let home = ac_core::Home::new(dir.path().join("home"));
        home.init().unwrap();
        let path = home.config_file();
        let app = App::new(
            &home,
            &path,
            None,
            Default::default(),
            super::super::Open::default(),
        );
        let ask = |id: &str, keys: Option<&[&str]>, swap: bool| {
            let keys = keys.map(|k| k.iter().map(|k| (*k).to_owned()).collect());
            let id = id.to_owned();
            key(State(Arc::clone(&app)), Json(KeyReq { id, keys, swap }))
        };
        let keys = |got: &serde_json::Value, id: &str| {
            let all = got["actions"].as_array().unwrap();
            all.iter().find(|a| a["id"] == id).unwrap()["keys"].clone()
        };
        assert!(ask("mark", Some(&["x"]), false).await.is_err());
        let got = ask("mark", Some(&["x"]), true).await.unwrap().0;
        assert_eq!(
            (keys(&got, "mark"), keys(&got, "line-cut")),
            (json!(["x"]), json!(["m"]))
        );
        // Put back, each has its own again and nothing of it is in the file.
        let _ = ask("mark", None, true).await.unwrap();
        assert!(Config::load(&path).unwrap().keys.own.is_empty());
        let _ = ask("mark", Some(&["x"]), true).await.unwrap();
        // Back to the usual: nothing of it stays in the file.
        let _ = ask("line-cut", Some(&["ctrl+j"]), false).await.unwrap();
        let _ = ask("mark", None, false).await.unwrap();
        let _ = ask("line-cut", None, false).await.unwrap();
        assert!(Config::load(&path).unwrap().keys.own.is_empty());
        let got = set(State(Arc::clone(&app)), Json(SetReq { set: Set::Premiere }));
        assert_eq!(keys(&got.await.unwrap().0, "from-here"), json!(["i"]));
    }
}
