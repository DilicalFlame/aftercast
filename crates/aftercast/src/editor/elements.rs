//! What the canvas puts on a video: pictures the page draws or is given (text, shapes,
//! overlays, uploads), kept in the project's `elements/`, and the open fonts it draws
//! text with, kept in the home's `fonts/`.

use std::fs;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Api, App, refuse};
use crate::favorites;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/api/element",
            post(element).layer(DefaultBodyLimit::max(48 << 20)),
        )
        .route("/api/shape", post(shape))
        .route("/api/favorites", get(favorite_list))
        .route("/api/favorite/preview", get(favorite_preview))
        .route("/api/favorite", post(favorite))
        .route("/api/fonts", get(fonts))
        .route("/api/fonts/install", post(install))
}

#[derive(Deserialize)]
struct ElementReq {
    /// The picture, in base64.
    data: String,
    ext: String,
}

/// Keeps a picture in the project; a clip plays it by the path given back.
async fn element(State(app): State<Arc<App>>, Json(req): Json<ElementReq>) -> Api {
    let ext = req.ext.to_ascii_lowercase();
    if !["png", "jpg", "jpeg", "webp", "gif"].contains(&ext.as_str()) {
        return Err(refuse("Only pictures: png, jpg, webp or gif"));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(req.data.as_bytes())
        .map_err(refuse)?;
    let name: String = Sha256::digest(&bytes)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = format!("elements/{name}.{ext}");
    let dir = app.dir().map_err(refuse)?;
    fs::create_dir_all(dir.join("elements")).map_err(refuse)?;
    fs::write(dir.join(&file), bytes).map_err(refuse)?;
    Ok(Json(json!({ "file": file })))
}

#[derive(Deserialize)]
struct ShapeReq {
    drawing: ac_render::draw::Drawing,
    /// Only to be looked at: the picture itself, nothing kept.
    #[serde(default)]
    look: bool,
}

/// A drawing's picture, kept in the project.
async fn shape(State(app): State<Arc<App>>, Json(req): Json<ShapeReq>) -> Api {
    if req.look {
        let bytes = ac_render::draw::png(&req.drawing).map_err(refuse)?;
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        return Ok(Json(json!({ "data": data })));
    }
    let dir = app.dir().map_err(refuse)?;
    let file = crate::shape_cmd::keep(&dir, &req.drawing).map_err(refuse)?;
    Ok(Json(json!({ "file": file })))
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

async fn favorite_preview(State(app): State<Arc<App>>, Query(q): Query<Named>) -> Response {
    match favorites::preview(app.home.root(), &q.name).and_then(|p| std::fs::read(p).ok()) {
        Some(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn favorite_list(State(app): State<Arc<App>>) -> Json<Value> {
    let list = favorites::list(app.home.root());
    let names: Vec<Value> = list
        .iter()
        .map(|f| {
            let png = favorites::preview(app.home.root(), &f.name).is_some();
            json!({ "name": f.name, "clips": f.clips.len(), "preview": png })
        })
        .collect();
    Json(json!({ "favorites": names }))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase", tag = "do")]
enum FavoriteReq {
    Save { name: String, ids: Vec<String> },
    Add { name: String, at: f64 },
    Remove { name: String },
}

/// Keeps clips as a favourite, puts one on the timeline, or forgets it.
async fn favorite(State(app): State<Arc<App>>, Json(req): Json<FavoriteReq>) -> Api {
    let root = app.home.root();
    if let FavoriteReq::Remove { name } = &req {
        favorites::remove(root, name).map_err(refuse)?;
        return Ok(Json(json!({})));
    }
    let dir = app.dir().map_err(refuse)?;
    let mut ctx = app.ctx().map_err(refuse)?;
    let plan = favorites::plan(&mut ctx, &dir).map_err(refuse)?;
    let ids = match req {
        FavoriteReq::Save { name, ids } => {
            favorites::save(root, &dir, &plan, &name, &ids, &ctx.config.paths.ffmpeg)
                .map_err(refuse)?;
            Vec::new()
        }
        FavoriteReq::Add { name, at } => {
            favorites::put(root, &dir, &plan, &name, at).map_err(refuse)?
        }
        FavoriteReq::Remove { .. } => Vec::new(),
    };
    Ok(Json(json!({ "ids": ids })))
}

/// The families offered, each under an open licence (OFL or Apache), as Fontsource names
/// them; `true`: it writes Hindi too.
const FAMILIES: [(&str, bool); 44] = [
    ("inter", false),
    ("roboto", false),
    ("open-sans", false),
    ("lato", false),
    ("montserrat", false),
    ("poppins", true),
    ("nunito", false),
    ("work-sans", false),
    ("raleway", false),
    ("rubik", false),
    ("josefin-sans", false),
    ("space-grotesk", false),
    ("syne", false),
    ("oswald", false),
    ("bebas-neue", false),
    ("anton", false),
    ("archivo-black", false),
    ("teko", true),
    ("righteous", false),
    ("bangers", false),
    ("fredoka", false),
    ("comfortaa", false),
    ("quicksand", false),
    ("playfair-display", false),
    ("merriweather", false),
    ("lora", false),
    ("libre-baskerville", false),
    ("cormorant-garamond", false),
    ("dm-serif-display", false),
    ("abril-fatface", false),
    ("lobster", false),
    ("pacifico", false),
    ("dancing-script", false),
    ("caveat", false),
    ("great-vibes", false),
    ("satisfy", false),
    ("permanent-marker", false),
    ("fira-code", false),
    ("jetbrains-mono", false),
    ("noto-sans-devanagari", true),
    ("tiro-devanagari-hindi", true),
    ("yatra-one", true),
    ("rozha-one", true),
    ("kalam", true),
];

/// The font files there are: those fetched, as `{id}-{weight}-{subset}.ttf`, and any the
/// owner put there. `faces`: each `.ttf` or `.otf` with the family it names itself.
async fn fonts(State(app): State<Arc<App>>) -> Json<Value> {
    let mut files: Vec<String> = fs::read_dir(app.home.root().join("fonts"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            [".woff2", ".ttf", ".otf"]
                .iter()
                .any(|x| n.to_lowercase().ends_with(x))
        })
        .collect();
    files.sort();
    let faces = ac_render::font::faces(&app.home.root().join("fonts"));
    Json(json!({ "files": files, "faces": faces, "families": FAMILIES.len() }))
}

/// Fetches the fonts not yet in the home, from Fontsource's mirror.
async fn install(State(app): State<Arc<App>>) -> Api {
    let dir = app.home.root().join("fonts");
    app.start("fonts", move |ctx| {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        ctx.begin_task("fonts", ctx.derived("logs/fonts.log"));
        let client = reqwest::blocking::Client::new();
        let mut failed = None;
        for (i, (id, hindi)) in FAMILIES.iter().enumerate() {
            ctx.set_progress(i as f64 / FAMILIES.len() as f64);
            let subsets: &[&str] = if *hindi {
                &["latin", "devanagari"]
            } else {
                &["latin"]
            };
            for subset in subsets {
                for weight in [400, 700] {
                    // As .ttf: ffmpeg burns text with it too, which it cannot with .woff2.
                    let to = dir.join(format!("{id}-{weight}-{subset}.ttf"));
                    if to.exists() {
                        continue;
                    }
                    let url = format!(
                        "https://cdn.jsdelivr.net/fontsource/fonts/{id}@latest/{subset}-{weight}-normal.ttf"
                    );
                    match client.get(url).send().and_then(|r| r.error_for_status()) {
                        Ok(r) => {
                            let bytes = r.bytes().map_err(|e| e.to_string())?;
                            fs::write(&to, bytes).map_err(|e| e.to_string())?;
                        }
                        // Many families have one weight only.
                        Err(e) if e.status().is_some() => {}
                        Err(e) => failed = Some(e.to_string()),
                    }
                }
            }
        }
        ctx.end();
        failed.map_or(Ok(()), |e| Err(format!("some fonts were not fetched: {e}")))
    })
}
